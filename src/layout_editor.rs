use crate::*;
#[no_mangle]
pub unsafe extern "C" fn sheet_editor() {
    open_sheets(SHEETS);
}

#[no_mangle]
pub unsafe extern "C" fn layout_command(cmd: i32) -> bool {
    if cmd < LY_SEND || cmd > LY_NEXT {
        return false;
    }
    if cmd == LY_OUTLINE {
        setbool(
            app().prefs.get(),
            c"layoutDrawingSheet".as_ptr().cast_mut(),
            !flag(app().prefs.get(), c"layoutDrawingSheet".as_ptr().cast_mut()),
        );
        preferences_save();
        show_view(PLAN_VIEW);
        update_ui();
        redraw();
    } else if cmd == LY_SETUP {
        setup_drawing_sheet(app().main.get());
    } else if cmd == LY_PREVIEW || cmd == LY_PLAN_PDF {
        quick_output(app().main.get(), cmd);
    } else {
        open_sheets(cmd);
    }
    return true;
}

unsafe fn warning(h: *mut c_void, s: *mut u16) {
    native_prompt(h, s, wide_ptr!("Layout Sheets"), (0 | 48) as u32);
}

unsafe fn choose_page(
    h: *mut c_void,
    layout: *mut Json,
    current: i32,
    include_master: bool,
) -> i32 {
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    if include_master {
        list_row(
            rows,
            c"0   Page Template".as_ptr().cast_mut(),
            c"Items repeated on each page".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let s: *mut Json = at(a, i);
                let mut title: [i8; 1280] = [0; 1280];
                snprintf(
                    &raw mut title as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s   %s".as_ptr().cast_mut(),
                    text(s, c"number".as_ptr().cast_mut()),
                    text(s, c"name".as_ptr().cast_mut()),
                );
                list_row(
                    rows,
                    &raw mut title as *mut i8,
                    text(s, c"description".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    let index: i32 = ChoicePrompt::read(
        if (include_master as i32) != 0 {
            wide_str!("Go To Layout Page")
        } else {
            wide_str!("Choose Layout Page")
        },
        PlanRef::from_raw(rows),
        clamp(
            (current + (include_master as i32)) as f64,
            0.0f64,
            (count(rows) - 1) as f64,
        ) as i32,
        wide_str!("Choose"),
    )
    .show(h);
    drop(rows);
    return index - (include_master as i32);
}

thread_local! {static OUTPUT_STYLE:std::cell::Cell<SheetStyle>=std::cell::Cell::default();}
fn pdf_suggestion(
    current: &DrawingPath,
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    quick: bool,
) -> Option<DrawingPath> {
    let project = layout.field(c"titleBlock").text(c"project");
    let extension = [46, 112, 100, 102];
    if quick {
        let blank = project
            .to_bytes()
            .iter()
            .all(|ch| matches!(ch, b' ' | b'\t' | b'\r' | b'\n'));
        let suffix = if !blank {
            c""
        } else if page.is_null() {
            c"Floor Plans"
        } else {
            page.text(c"name")
        };
        return export_name(current, project, suffix, &extension);
    }
    if page.is_null() {
        return export_name(current, project, c"", &extension);
    }
    let mut suffix = Vec::with_capacity(1369);
    suffix.extend(page.text(c"number").to_bytes().iter().take(128));
    suffix.push(b' ');
    suffix.extend(page.text(c"name").to_bytes().iter().take(1240));
    let suffix = std::ffi::CString::new(suffix).ok()?;
    export_name(current, c"", &suffix, &extension)
}

/// # Safety
/// The editor thread lends a live layout and optional page. The caller
/// supplies a full path buffer, as for export_filename.
#[no_mangle]
pub unsafe extern "C" fn pdf_name(path: *mut u16, layout: *mut Json, page: *mut Json, quick: bool) {
    if path.is_null() {
        return;
    }
    let name = pdf_suggestion(
        &DrawingPath::current(&app()),
        PlanRef::from_raw(layout),
        PlanRef::from_raw(page),
        quick,
    )
    .unwrap_or_default();
    put_wide(path, DRAWING_PATH_UNITS, name.units());
}

unsafe fn save_pages(
    h: *mut c_void,
    layout: *mut Json,
    order: &[i32],
    quick: bool,
    style: SheetStyle,
) {
    let _busy = EditorGuard::enter();
    let suggestion = {
        let layout = PlanRef::from_raw(layout);
        let page = match order {
            [index] => layout.field(c"sheets").at(*index),
            _ => PlanRef::empty(),
        };
        pdf_suggestion(&DrawingPath::current(&app()), layout, page, quick).unwrap_or_default()
    };
    let Some(path) = choose_file(
        suggestion.units(),
        true,
        "pdf",
        "PDF documents (*.pdf)\0*.pdf\0",
    ) else {
        return;
    };
    let ok = StagedFile::create(&path).is_some_and(|out| {
        let _cursor = WaitCursor::enter();
        let written = pdf_pages(out.stream(), layout, order, style);
        out.finish(written)
    });
    if !ok {
        warning(
            h,
            wide_ptr!(
                "Could not save the complete PDF. Check each page for unavailable views or items."
            ),
        );
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct OutputPreview {
    pub layout: *mut Json,
    pub page: i32,
}
fn selection_style(d: PlanRef<'_>) -> SheetStyle {
    let color0: i32 = if (d.is(c"color", c"gray") as i32) != 0 {
        PRINT_GRAY
    } else {
        (if (d.is(c"color", c"bw") as i32) != 0 {
            PRINT_BW
        } else {
            PRINT_COLOR
        })
    };
    return SheetStyle {
        color: color0,
        fine: !d.flag(c"weights"),
    };
}

unsafe extern "C" fn output_preview(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let opts: *mut OutputPreview = ctx as *mut OutputPreview;
    let layout: *mut Json = if !(*opts).layout.is_null() {
        (*opts).layout
    } else {
        quick_sheets(plan(), draft)
    };
    let a = get(layout, c"sheets".as_ptr().cast_mut());
    let order =
        crate::layout::chosen_pages(PlanRef::from_raw(a), (*opts).page, PlanRef::from_raw(draft));
    let n = order.len() as i32;
    let s = order.first().map_or(null_mut(), |&idx| at(a, idx));
    let mut caption = [0; 768];
    write_wide(&mut caption, c"No pages in this range");
    FillRect(dc, &raw mut r, GetSysColorBrush(12));
    let mut status0: tagRECT = r;
    let mut tm: tagTEXTMETRICW = tagTEXTMETRICW::default();
    GetTextMetricsW(dc, &raw mut tm);
    status0.top = {
        let place = &raw mut r.bottom;
        *place = (*place) - (tm.tmHeight * 2 + 8);
        *place
    };
    if !s.is_null() {
        let mut number0: [u16; 128] = [0; 128];
        let mut title: [u16; 512] = [0; 512];
        write_wide(&mut number0, PlanRef::from_raw(s).text(c"number"));
        write_wide(&mut title, PlanRef::from_raw(s).text(c"name"));
        let frame: PaperFrame = sheet_frame(layout, s);
        let area: tagRECT = fit_rect(r, frame, 1.0f64, v(0.0f64, 0.0f64));
        let ok: bool = draw_output(
            dc,
            layout,
            s,
            area,
            selection_style(PlanRef::from_raw(draft)),
        );
        swprintf(
            &raw mut caption as *mut u16,
            (((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d page%ls   %ls   %ls\n%.2f x %.2f in%ls"),
            n,
            if n > 1 { wide_ptr!("s") } else { wide_ptr!("") },
            &raw mut number0 as *mut u16,
            &raw mut title as *mut u16,
            frame.w,
            frame.h,
            if (ok as i32) != 0 {
                wide_ptr!("")
            } else {
                wide_ptr!("   Unavailable view")
            },
        );
    }
    FillRect(dc, &raw mut status0, GetSysColorBrush(15));
    SetTextColor(dc, GetSysColor(18));
    SetBkMode(dc, 1);
    status0.top += 4;
    DrawTextW(
        dc,
        &raw mut caption as *mut u16,
        -1i32,
        &raw mut status0,
        ((1 | 2048) | 32768) as u32,
    );
    if (*opts).layout.is_null() {
        drop(layout);
    }
}

fn output_fields(fields: &mut [Setting], mut draft: PlanEdit<'_>, pdf: bool) -> i32 {
    let [color, weights, scaling] = fields else {
        return 0;
    };
    let style = OUTPUT_STYLE.get();
    let value = match style.color {
        PRINT_GRAY => c"gray",
        PRINT_BW => c"bw",
        _ => c"color",
    };
    draft.set_text(c"color", value);
    draft.set_flag(c"weights", !style.fine);
    *color = Setting {
        page: wide_ptr!("Output"),
        path: c"color".as_ptr().cast_mut(),
        label: wide_ptr!("Print colors"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"color=Color|gray=Grayscale|bw=Black and white"
            .as_ptr()
            .cast_mut(),
        ..Default::default()
    };
    *weights = Setting {
        page: wide_ptr!("Output"),
        path: c"weights".as_ptr().cast_mut(),
        label: wide_ptr!("Use line weights"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    *scaling = Setting {
        page: wide_ptr!("Output"),
        path: c"actual".as_ptr().cast_mut(),
        label: wide_ptr!("Printer scaling"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"scale=Actual size|fit=Fit to paper".as_ptr().cast_mut(),
        ..Default::default()
    };
    return if (pdf as i32) != 0 { 2 } else { 3 };
}

unsafe fn deliver_pages(
    h: *mut c_void,
    layout: *mut Json,
    order: &[i32],
    pdf: bool,
    quick: bool,
    d: *mut Json,
) {
    let settings = PlanRef::from_raw(d);
    let style = selection_style(settings);
    let actual = !settings.is(c"actual", c"fit");
    OUTPUT_STYLE.set(style);
    if pdf {
        save_pages(h, layout, order, quick, style);
    } else if !print_sheets(h, layout, order, actual, style) {
        warning(
            h,
            wide_ptr!("The printer could not complete this sheet set."),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn sheet_output(
    h: *mut c_void,
    layout: *mut Json,
    mut page: i32,
    pdf: bool,
    current: bool,
) {
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    if count(a) == 0 {
        if !pdf {
            quick_output(h, PRINT_PLAN);
        }
        return;
    }
    if count(a) > 128 {
        warning(h, wide_ptr!("Choose a layout with up to 128 pages."));
        return;
    }
    if ((current as i32) != 0 && page < 0) {
        page = choose_page(h, layout, 0, false);
    }
    if (current as i32) != 0 && at(a, page).is_null() {
        return;
    }
    let d: *mut Json = node(OBJECT);
    if current {
        setstr(d, c"mode".as_ptr().cast_mut(), c"page".as_ptr().cast_mut());
    }
    let mut f: [Setting; 5] = {
        let mut values = [Setting::default(); 5];
        values[0] = Setting {
            page: wide_ptr!("Output"),
            path: c"mode".as_ptr().cast_mut(),
            label: wide_ptr!("Pages"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"all=All nonempty pages|page=Current page|range=Page range"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        values[1] = Setting {
            page: wide_ptr!("Output"),
            path: c"range".as_ptr().cast_mut(),
            label: wide_ptr!("Page range (1-3, 5, 7)"),
            type_: LABEL,
            ..Default::default()
        };
        values
    };
    let nfields: i32 = 2 + output_fields(&mut f[2..], PlanEdit::from_raw(d), pdf);
    let mut context: OutputPreview = OutputPreview {
        layout: layout,
        page: page,
    };
    let mut ui: Inspector = Inspector {
        title: if (pdf as i32) != 0 {
            wide_ptr!("Export Layout as PDF")
        } else {
            wide_ptr!("Print Layout")
        },
        target: d,
        fields: &raw mut f as *mut Setting,
        count: nfields,
        owner: h,
        ..Default::default()
    };
    ui.diagram = Some(output_preview);
    ui.context = &raw mut context as *mut c_void;
    'cycle1: while inspect_settings(&raw mut ui) {
        let order = crate::layout::chosen_pages(
            PlanRef::from_raw(layout).field(c"sheets"),
            page,
            PlanRef::from_raw(d),
        );
        if !order.is_empty() {
            deliver_pages(h, layout, &order, pdf, false, d);
            break 'cycle1;
        }
        if is(d, c"mode".as_ptr().cast_mut(), c"page".as_ptr().cast_mut()) {
            warning(h, wide_ptr!("Select a numbered page first."));
        } else if (is(d, c"mode".as_ptr().cast_mut(), c"range".as_ptr().cast_mut()) as i32) != 0
            || (get(d, c"mode".as_ptr().cast_mut()).is_null()
                && (*text(d, c"range".as_ptr().cast_mut()) as i32) != 0)
        {
            warning(
                h,
                wide_ptr!("Enter page numbers or ranges within this set, for example 1-3, 5."),
            );
        } else {
            warning(h, wide_ptr!("There are no pages with anything on them. Choose a specific page or range to print blank pages."));
        }
    }
    drop(d);
}

#[no_mangle]
pub unsafe extern "C" fn setup_drawing_sheet(owner: *mut c_void) -> bool {
    let setup: *mut Json = drawing_setup(plan());
    let mut f: [Setting; 5] = [Setting { page: wide_ptr!("Drawing sheet"), path: c"paper".as_ptr().cast_mut(), label: wide_ptr!("Paper size"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing sheet"), path: c"orientation".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"landscape=Landscape|portrait=Portrait".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing sheet"), path: c"scale".as_ptr().cast_mut(), label: wide_ptr!("Drawing scale"), type_: CHOICE, initial: 4.0f64, min: 0.0f64, max: 0.0f64, options: c"1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Drawing sheet"), path: c"titleBlock".as_ptr().cast_mut(), label: wide_ptr!("Include title block"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Drawing sheet"), path: c"mono".as_ptr().cast_mut(), label: wide_ptr!("Black and white"), type_: CHECK_BOX, ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Drawing Sheet Setup"),
        target: setup,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        put(plan(), c"drawingSheet".as_ptr().cast_mut(), setup);
        changed(true);
    } else {
        drop(setup);
    }
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Preview {
    pub layout: *mut Json,
    pub page: i32,
    pub quick: bool,
    pub fit: bool,
    pub controls: DialogLayout,
}
unsafe fn preview_update(h: *mut c_void, e: *mut Preview) {
    if (*e).quick {
        let setup: *mut Json = drawing_setup(plan());
        drop((*e).layout);
        (*e).layout = quick_page(plan(), setup, (*e).fit);
        drop(setup);
    }
    let a: *mut Json = get((*e).layout, c"sheets".as_ptr().cast_mut());
    EnableWindow(GetDlgItem(h, 12), ((*e).page > 0) as i32);
    EnableWindow(GetDlgItem(h, 13), (((*e).page + 1 < count(a)) as i32));
    EnableWindow(GetDlgItem(h, 14), (*e).quick as i32);
    ShowWindow(
        GetDlgItem(h, 15),
        if ((*e).quick as i32) != 0 { 5 } else { 0 },
    );
    ((SendMessageW(
        GetDlgItem(h, 18),
        334u32,
        OUTPUT_STYLE.get().color as u64,
        0i64,
    ) as u32) as i32);
    CheckDlgButton(
        h,
        19,
        (if (OUTPUT_STYLE.get().fine as i32) != 0 {
            0
        } else {
            1
        }) as u32,
    );
    InvalidateRect(GetDlgItem(h, 10), null_mut::<tagRECT>(), 1);
}

fn fit_density(r: tagRECT, b: PaperFrame) -> f64 {
    return fmax(
        1.0f64,
        fmin(
            ((r.right - r.left - ui_px(16)) as f64) / b.w,
            ((r.bottom - r.top - ui_px(16)) as f64) / b.h,
        ),
    );
}

fn fit_rect(r: tagRECT, b: PaperFrame, zoom: f64, offset: V) -> tagRECT {
    let w: f64 = (r.right - r.left) as f64;
    let h: f64 = (r.bottom - r.top) as f64;
    let k: f64 = fit_density(r, b) * zoom;
    let x: i32 = round((r.left as f64) + (w - b.w * k) * 0.5f64 + offset.x) as i32;
    let y: i32 = round((r.top as f64) + (h - b.h * k) * 0.5f64 + offset.y) as i32;
    return tagRECT {
        left: x,
        top: y,
        right: x + (round(k * b.w) as i32),
        bottom: y + (round(k * b.h) as i32),
    };
}

unsafe extern "C" fn preview_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut Preview = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Preview);
    if msg == 272u32 {
        e = lp as *mut Preview;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static anchors: [DialogAnchor; 12] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 11,
                flags: GROW_X | MOVE_Y,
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
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        (*e).controls = dialog_layout(h, &anchors);
        let colors: *mut c_void = GetDlgItem(h, 18);
        ((SendMessageW(colors, 323u32, 0u64, wide_ptr!("Color") as i64) as u32) as i32);
        ((SendMessageW(colors, 323u32, 0u64, wide_ptr!("Grayscale") as i64) as u32) as i32);
        ((SendMessageW(colors, 323u32, 0u64, wide_ptr!("Black and white") as i64) as u32) as i32);
        preview_update(h, e);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*e).controls, msg, wp, lp) {
        return 1i64;
    }
    let layout: *mut Json = (*e).layout;
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let s: *mut Json = at(a, (*e).page);
    if msg == 43u32 && wp == 10u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        FillRect((*di).hDC, &raw mut (*di).rcItem, GetSysColorBrush(12));
        if s.is_null() {
            return 1i64;
        }
        let b: PaperFrame = sheet_frame(layout, s);
        let ok: bool = draw_output(
            (*di).hDC,
            layout,
            s,
            fit_rect((*di).rcItem, b, 1.0f64, v(0.0f64, 0.0f64)),
            OUTPUT_STYLE.get(),
        );
        let mut info: [i8; 1024] = [0; 1024];
        let mut buf: [u16; 1024] = [0; 1024];
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%d / %d    %s    %s    %.2f x %.2f in    %s"
                .as_ptr()
                .cast_mut(),
            (*e).page + 1,
            count(a),
            text(s, c"number".as_ptr().cast_mut()),
            text(s, c"name".as_ptr().cast_mut()),
            b.w,
            b.h,
            if (ok as i32) != 0 {
                (if ((*e).quick as i32) != 0 {
                    text(
                        at(get(s, c"items".as_ptr().cast_mut()), 0),
                        c"scale".as_ptr().cast_mut(),
                    )
                } else {
                    c"".as_ptr().cast_mut()
                })
            } else {
                c"Unavailable view or item".as_ptr().cast_mut()
            },
        );
        write_wide(&mut buf, fixed_cstr(&info));
        SetDlgItemTextW(h, 11, &raw mut buf as *mut u16);
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    'cases1: {
        match ((wp & 65535u64) as u16) as i32 {
            1 | 2 => {
                EndDialog(h, 1i64);
                return 1i64;
            }
            12 => {
                if (*e).page > 0 {
                    (*e).page -= 1;
                }
            }
            13 => {
                if (*e).page + 1 < count(a) {
                    (*e).page += 1;
                }
            }
            14 => {
                setup_drawing_sheet(h);
            }
            15 => {
                (*e).fit = IsDlgButtonChecked(h, 15) == 1u32;
            }
            16 | 17 => {
                sheet_output(
                    h,
                    layout,
                    (*e).page,
                    (((wp & 65535u64) as u16) as i32) == 16,
                    false,
                );
            }
            18 => {
                if ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
                    return 0i64;
                }
                let mode: i32 = (SendMessageW(GetDlgItem(h, 18), 327u32, 0u64, 0i64) as u32) as i32;
                if (mode >= 0 && mode < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32))
                {
                    OUTPUT_STYLE.set(SheetStyle {
                        color: mode,
                        ..OUTPUT_STYLE.get()
                    });
                }
                break 'cases1;
            }
            19 => {
                OUTPUT_STYLE.set(SheetStyle {
                    fine: IsDlgButtonChecked(h, 19) != 1,
                    ..OUTPUT_STYLE.get()
                });
            }
            _ => {
                return 0i64;
            }
        }
    }
    preview_update(h, e);
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn quick_output(owner: *mut c_void, cmd: i32) {
    if cmd == LY_PREVIEW {
        let mut e: Preview = Preview {
            quick: true,
            ..Default::default()
        };
        native_dialog(
            app().instance.get(),
            (211u16 as u64) as *mut u16,
            owner,
            preview_dialog,
            &raw mut e as i64,
        );
        drop(e.layout);
        return;
    }
    let setup: *mut Json = drawing_setup(plan());
    let levels: *mut Json = node(ARRAY);
    let source: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(source) {
            {
                let entry: *mut Json = push(levels, node(OBJECT));
                setstr(entry, c"id".as_ptr().cast_mut(), id(at(source, i)));
                setstr(
                    entry,
                    c"name".as_ptr().cast_mut(),
                    text(at(source, i), c"name".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    let all: *mut Json = push(levels, node(OBJECT));
    setstr(all, c"id".as_ptr().cast_mut(), c"*".as_ptr().cast_mut());
    setstr(
        all,
        c"name".as_ptr().cast_mut(),
        c"All floors (one page each)".as_ptr().cast_mut(),
    );
    setstr(setup, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(
        setup,
        c"layerSetId".as_ptr().cast_mut(),
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
    );
    if !scale_fits(plan(), setup) {
        setstr(
            setup,
            c"scale".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
    }
    let pdf: bool = cmd == LY_PLAN_PDF;
    let mut f: [Setting; 9] = {
        let mut values = [Setting::default(); 9];
        values[0] = Setting {
            page: wide_ptr!("Plan"),
            path: c"levelId".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: levels,
        };
        values[1] = Setting {
            page: wide_ptr!("Plan"),
            path: c"layerSetId".as_ptr().cast_mut(),
            label: wide_ptr!("Layer set"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"layerSets".as_ptr().cast_mut()),
        };
        values[2] = Setting { page: wide_ptr!("Plan"), path: c"scale".as_ptr().cast_mut(), label: wide_ptr!("Drawing scale"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Fit at standard scale|1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut(), ..Default::default() };
        values[3] = Setting { page: wide_ptr!("Plan"), path: c"paper".as_ptr().cast_mut(), label: wide_ptr!("Paper"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1".as_ptr().cast_mut(), ..Default::default() };
        values[4] = Setting {
            page: wide_ptr!("Plan"),
            path: c"orientation".as_ptr().cast_mut(),
            label: wide_ptr!("Orientation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"landscape=Landscape|portrait=Portrait".as_ptr().cast_mut(),
            ..Default::default()
        };
        values[5] = Setting {
            page: wide_ptr!("Plan"),
            path: c"titleBlock".as_ptr().cast_mut(),
            label: wide_ptr!("Border and title block"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        values
    };
    let nfields: i32 = 6 + output_fields(&mut f[6..], PlanEdit::from_raw(setup), pdf);
    if flag(setup, c"mono".as_ptr().cast_mut()) {
        setstr(
            setup,
            c"color".as_ptr().cast_mut(),
            c"bw".as_ptr().cast_mut(),
        );
    }
    let mut context: OutputPreview = OutputPreview::default();
    let mut ui: Inspector = Inspector {
        title: if (pdf as i32) != 0 {
            wide_ptr!("Export Floor Plan as PDF")
        } else {
            wide_ptr!("Print Floor Plan")
        },
        target: setup,
        fields: &raw mut f as *mut Setting,
        count: nfields,
        owner: owner,
        ..Default::default()
    };
    ui.diagram = Some(output_preview);
    ui.context = &raw mut context as *mut c_void;
    if inspect_settings(&raw mut ui) {
        let layout: *mut Json = quick_sheets(plan(), setup);
        let order = crate::layout::chosen_pages(
            PlanRef::from_raw(layout).field(c"sheets"),
            0,
            PlanRef::empty(),
        );
        if !order.is_empty() {
            deliver_pages(owner, layout, &order, pdf, true, setup);
        } else {
            warning(
                owner,
                wide_ptr!("Choose a floor or a set of 1 to 128 floors."),
            );
        }
        drop(layout);
    }
    drop(levels);
    drop(setup);
}

const LY_SELECT: i32 = 8001;
const LY_EDIT: i32 = 8002;
const LY_REMOVE: i32 = 8003;
const LY_PROPERTIES: i32 = 8004;
const LY_REFIT: i32 = 8005;
const LY_FRAME: i32 = 8006;
const LY_PAGE_SETUP: i32 = 8007;
const LY_PDF: i32 = 8008;
const LY_UNDO: i32 = 8009;
const LY_REDO: i32 = 8010;
const LY_COPY_ITEMS: i32 = 8011;
const LY_PASTE: i32 = 8012;
const LY_CUT: i32 = 8013;
const LY_DUP_ITEMS: i32 = 8014;
const LY_ALL: i32 = 8015;
const LY_FRONT: i32 = 8016;
const LY_BACK: i32 = 8017;
const LY_REVISIONS_EDIT: i32 = 8018;
const LY_PRINT: i32 = 8019;
const LY_SHEET_SETUP: i32 = 8020;
const LY_LEFT_ALIGN: i32 = 8021;
const LY_RIGHT_ALIGN: i32 = 8022;
const LY_TOP_ALIGN: i32 = 8023;
const LY_BOTTOM_ALIGN: i32 = 8024;
const LY_CENTER_H: i32 = 8025;
const LY_CENTER_V: i32 = 8026;
const LY_SPREAD_H: i32 = 8027;
const LY_SPREAD_V: i32 = 8028;
const LY_RELINK: i32 = 8029;
const LY_REFRESH_ONE: i32 = 8030;
const LY_CENTER_VIEW: i32 = 8031;
const LY_REPLACE: i32 = 8032;
const LY_TABLE_CONTENT: i32 = 8033;
const LY_TABLE_FIT: i32 = 8034;
const IDLE: i32 = 0;
const PAN_PAGE: i32 = 1;
const MOVE_ITEMS: i32 = 2;
const RESIZE_ITEM: i32 = 3;
const PAN_VIEWPORT: i32 = 4;
const DRAW_SHAPE: i32 = 5;
const SELECT_WINDOW: i32 = 6;
struct SheetEditor {
    owner: *mut c_void,
    canvas: *mut c_void,
    closed: std::rc::Rc<std::cell::Cell<bool>>,
    layout: json::Owned,
    master: json::Owned,
    clipboard: json::Owned,
    clip_images: json::Owned,
    original: Option<json::Owned>,
    page: i32,
    item: i32,
    tool: i32,
    initial: i32,
    handle: i32,
    selected: [bool; 2048],
    snap: bool,
    arming: bool,
    space: bool,
    gesture: i32,
    sheet: tagRECT,
    start: V,
    end: V,
    offset: V,
    drag_start: V,
    guide_x: bool,
    guide_y: bool,
    guide: V,
    zoom: f64,
    placing: bool,
    draft_stamp: u64,
    document_stamp: u64,
    drawing: Option<DrawingMark>,
    frame: DialogLayout,
    refresh_panels: bool,
}

impl SheetEditor {
    fn new(layout: json::Owned, initial: i32, page: i32) -> Self {
        let mut editor = Self {
            owner: null_mut(),
            canvas: null_mut(),
            closed: std::rc::Rc::new(std::cell::Cell::new(false)),
            master: page_template(layout.view()),
            layout,
            clipboard: json::Owned::empty_array(),
            clip_images: json::Owned::empty_object(),
            original: None,
            page: -1,
            item: -1,
            tool: LY_SELECT,
            initial,
            handle: 0,
            selected: [false; 2048],
            snap: true,
            arming: false,
            space: false,
            gesture: IDLE,
            sheet: tagRECT::default(),
            start: V::default(),
            end: V::default(),
            offset: V::default(),
            drag_start: V::default(),
            guide_x: false,
            guide_y: false,
            guide: V::default(),
            zoom: 1.,
            placing: false,
            draft_stamp: 0,
            document_stamp: 0,
            drawing: None,
            frame: DialogLayout::default(),
            refresh_panels: false,
        };
        switch_sheet(&mut editor, page);
        editor
    }
    fn page_view(&self) -> PlanRef<'_> {
        if self.page < 0 {
            self.master.view()
        } else {
            self.layout.view().field(c"sheets").at(self.page)
        }
    }
    fn items(&self) -> PlanRef<'_> {
        page_items(self.layout.view(), self.page_view())
    }
    fn item_view(&self) -> PlanRef<'_> {
        self.items().at(self.item)
    }
    fn items_edit(&mut self) -> PlanEdit<'_> {
        if self.page < 0 {
            self.layout.edit().into_field(c"master")
        } else {
            self.layout
                .edit()
                .into_field(c"sheets")
                .into_at(self.page)
                .into_field(c"items")
        }
    }
    fn item_index(&self, index: i32) -> Option<usize> {
        let k = usize::try_from(index).ok()?;
        (k < self.selected.len() && !self.items().at(index).is_null()).then_some(k)
    }
    fn current(&self) -> bool {
        !self.closed.get() && self.drawing.is_some_and(DrawingMark::current)
    }
    fn cancel_items(&mut self, revert: bool) {
        if let Some(original) = self.original.take().filter(|_| revert) {
            if self.page < 0 {
                self.layout.edit().replace(c"master", original)
            } else {
                self.layout
                    .edit()
                    .field(c"sheets")
                    .at(self.page)
                    .replace(c"items", original)
            }
        }
    }
}

struct SheetHost {
    editor: std::cell::RefCell<SheetEditor>,
    closed: std::rc::Rc<std::cell::Cell<bool>>,
    repaint: std::cell::Cell<bool>,
    cancel: std::cell::Cell<bool>,
    refreshing: std::cell::Cell<bool>,
}

impl SheetHost {
    fn new(editor: SheetEditor) -> Self {
        Self {
            closed: editor.closed.clone(),
            editor: std::cell::RefCell::new(editor),
            repaint: std::cell::Cell::new(false),
            cancel: std::cell::Cell::new(false),
            refreshing: std::cell::Cell::new(false),
        }
    }
    fn edit<T>(&self, f: impl FnOnce(&mut SheetEditor) -> T) -> Option<T> {
        if self.closed.get() {
            return None;
        }
        let mut editor = self.editor.try_borrow_mut().ok()?;
        Some(f(&mut editor))
    }

    /// # Safety
    /// This is a live session on its UI thread. A callback may destroy the
    /// tab. Only use the canvas and owner while their session is open.
    unsafe fn update<T>(&self, f: impl FnOnce(&mut SheetEditor) -> T) -> Option<T> {
        let (result, owner, canvas, panels) = self.edit(|editor| {
            let value = f(editor);
            if self.cancel.replace(false) && !self.closed.get() && editor.gesture != IDLE {
                unsafe { clear_drag(editor, true) }
            }
            (
                value,
                editor.owner,
                editor.canvas,
                std::mem::take(&mut editor.refresh_panels),
            )
        })?;
        if self.closed.get() {
            return None;
        }
        if self.repaint.replace(false) && !canvas.is_null() {
            unsafe { InvalidateRect(canvas, null_mut(), 0) };
        }
        // The Layers panel reads the draft synchronously. Release the edit
        // before refreshing it and coalesce repeated requests from the panel.
        if panels && !self.refreshing.get() && !owner.is_null() {
            let _refreshing = TemporaryCell::new(&self.refreshing, true);
            let active = || !self.closed.get() && workspace_active() == owner;
            if active() {
                unsafe { layout_checks(GetMenu(app().main.get())) }
            }
            if active() {
                unsafe { tools_refresh() }
            }
            if active() {
                unsafe { browser_refresh(P_LAYERS, true) }
            }
            if active() {
                unsafe { browser_refresh(P_PROJECT, false) }
            }
            if active() {
                unsafe { status() }
            }
        }
        (!self.closed.get()).then_some(result)
    }

    /// # Safety
    /// The registered workspace receives Windows messages for this tab.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if matches!(msg, 2 | 130) {
            self.closed.set(true);
            return i64::from(msg == 2);
        }
        // SAFETY: the binding keeps the state alive for this whole call.
        if let Some(result) =
            unsafe { self.update(|editor| sheet_dialog(editor, window, msg, wp, lp)) }
        {
            return result;
        }
        if msg == 43 && wp == 25 && window.is_live() {
            self.repaint.set(true);
            return 1;
        }
        0
    }
}

thread_local! {
    static ACTIVE_SHEET:std::cell::Cell<[i8;512]>=const {std::cell::Cell::new([0;512])};
}

#[no_mangle]
pub extern "C" fn reset_sheet_selection() {
    ACTIVE_SHEET.set([0; 512]);
}

fn current_sheet(sheets: PlanRef<'_>) -> i32 {
    let saved = ACTIVE_SHEET.get();
    let id = fixed_cstr(&saved);
    if sheets.count() == 0 || id == c"__master__" {
        return -1;
    }
    sheets.id_index(id).unwrap_or(0)
}

fn page_available(cmd: i32, page: i32, n: i32) -> bool {
    'cases1: {
        match cmd {
            LY_BEFORE | LY_AFTER => {
                return n < 128;
            }
            LY_COPY => {
                return page >= 0 && n < 128;
            }
            LY_DELETE | LY_SHEET_SETUP => {
                return page >= 0;
            }
            LY_UP => {
                return page > 0;
            }
            LY_DOWN => {
                return page >= 0 && page + 1 < n;
            }
            LY_RENUMBER | LY_UPDATE | LY_LIVE | LY_PLOTS | LY_REVISION | LY_PREV | LY_NEXT
            | PDF_FILE | LY_SHEET_PDF => {
                return n > 0;
            }
            _ => {
                return true;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn layout_checks(menu: *mut c_void) {
    let sheets = PlanRef::from_raw(plan()).property(c"layout.sheets");
    let page = current_sheet(sheets);
    let n = sheets.count();
    let mut commands: [i32; 15] = [
        LY_BEFORE,
        LY_AFTER,
        LY_COPY,
        LY_DELETE,
        LY_UP,
        LY_DOWN,
        LY_RENUMBER,
        LY_UPDATE,
        LY_LIVE,
        LY_PLOTS,
        LY_REVISION,
        LY_PREV,
        LY_NEXT,
        PDF_FILE,
        LY_SHEET_PDF,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 15]>() / size_of::<i32>()) as i32)) {
            {
                let cmd: i32 = commands[i as usize];
                EnableMenuItem(
                    menu,
                    cmd as u32,
                    (0 | (if (page_available(cmd, page, n) as i32) != 0 {
                        0
                    } else {
                        1
                    })) as u32,
                );
            }
            i += 1;
        }
    }
}

// These pointers are only for legacy sheet operations. Each borrows
// storage in the private draft, never in the active drawing.
fn page_of(e: &mut SheetEditor) -> *mut Json {
    if e.page < 0 {
        e.master.as_mut_ptr()
    } else {
        e.layout.edit().field(c"sheets").at(e.page).as_mut_ptr()
    }
}

fn items_of(e: &mut SheetEditor) -> *mut Json {
    e.items_edit().as_mut_ptr()
}
fn primary(e: &mut SheetEditor) -> *mut Json {
    let item = e.item;
    e.items_edit().at(item).as_mut_ptr()
}

fn selected_count0(e: &SheetEditor) -> i32 {
    e.selected
        .iter()
        .take(e.items().count() as usize)
        .filter(|&&on| on)
        .count() as i32
}
fn choose_one(e: &mut SheetEditor, index: i32) {
    e.placing = false;
    e.selected.fill(false);
    e.item = -1;
    if let Some(i) = e.item_index(index) {
        e.selected[i] = true;
        e.item = index
    }
}
fn home_sheet(e: &mut SheetEditor) {
    e.zoom = 1.;
    e.offset = v(0., 0.)
}
fn switch_sheet(e: &mut SheetEditor, page: i32) {
    if e.closed.get() {
        return;
    }
    let n = e.layout.view().field(c"sheets").count();
    e.page = page.clamp(-1, n - 1);
    ACTIVE_SHEET.set(fixed_text(if n != 0 { e.page_view().id() } else { c"" }));
    choose_one(e, -1);
    home_sheet(e);
    e.arming = false;
    e.tool = LY_SELECT;
}
fn rebuild_master(e: &mut SheetEditor) {
    e.master = page_template(e.layout.view());
}

/// # Safety
/// Borrow the current drawing and library on the editor thread. Never
/// replace a draft in the middle of a gesture.
unsafe fn sync_sheet(e: &mut SheetEditor, force: bool) {
    if e.closed.get() || e.gesture != IDLE {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let stamp = drawing.field(c"layout").stamp(0);
    if !force && stamp == e.document_stamp && e.drawing.is_some_and(DrawingMark::same_drawing) {
        e.drawing = DrawingMark::capture();
        return;
    }
    let Some(layout) = draft_layout(unsafe { PlanRef::from_raw(scene_library().data) }, drawing)
    else {
        e.drawing = None;
        return;
    };
    e.layout = layout;
    rebuild_master(e);
    switch_sheet(e, e.page);
    e.draft_stamp = e.layout.view().stamp(0);
    e.document_stamp = stamp;
    e.drawing = DrawingMark::capture();
}

/// # Safety
/// The tab holds the only edit to its detached draft. Recheck the
/// drawing after modal controls, before handing an owned copy to history.
unsafe fn remember_sheet(e: &mut SheetEditor) {
    if e.closed.get() {
        return;
    }
    let source = unsafe { PlanRef::from_raw(plan()) }
        .field(c"layout")
        .stamp(0);
    if !e.current() || source != e.document_stamp {
        unsafe { sync_sheet(e, true) }
        return;
    }
    if e.page >= 0 {
        ACTIVE_SHEET.set(fixed_text(e.page_view().id()))
    }
    let stamp = e.layout.view().stamp(0);
    if stamp == e.draft_stamp {
        return;
    }
    let Some(draft) = e.layout.view().duplicate() else {
        return;
    };
    // SAFETY: the private copy is independent of the plan. No drawing
    // borrow survives commit, which can restore the previous snapshot.
    let (drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let ok = install_layout(drawing, library, draft)
        && unsafe { commit_action(app().doc.as_ptr(), c"Edit layout".as_ptr().cast_mut()) };
    if ok {
        e.layout.edit().unset(c"_pictures");
        e.layout.edit().unset(c"_printLayers");
        e.draft_stamp = e.layout.view().stamp(0);
        e.document_stamp = unsafe { PlanRef::from_raw(plan()) }
            .field(c"layout")
            .stamp(0);
        e.drawing = DrawingMark::capture();
    } else {
        app().clear_selection();
        unsafe { sync_sheet(e, true) }
    }
    unsafe { refresh() };
    if !ok && !e.closed.get() {
        unsafe {
            warning(
                e.owner,
                wide_ptr!("This edit could not be saved. The previous layout was restored."),
            )
        };
    }
}

unsafe fn sheet_status(e: &mut SheetEditor, ok: bool) {
    let s: *mut Json = page_of(e);
    let b: PaperFrame = sheet_frame(e.layout.as_mut_ptr(), s);
    let mut hint: [i8; 1200] = [0; 1200];
    let mut wide0: [u16; 1200] = [0; 1200];
    let mut tip: *mut i8 =
        c"Drag to move or resize. Alt+drag pans inside a plan. Use the wheel to zoom."
            .as_ptr()
            .cast_mut();
    if !ok {
        tip = c"A view or picture is unavailable. Relink or remove it before export."
            .as_ptr()
            .cast_mut();
    } else if e.placing {
        tip = c"Click to position the view. Esc keeps the suggested position."
            .as_ptr()
            .cast_mut();
    } else if sheet_plot_stale(PlanRef::from_raw(primary(e))) {
        tip = c"The model has changed. Update the selected view to see the latest drawing."
            .as_ptr()
            .cast_mut();
    } else if e.tool != LY_SELECT {
        let actions: *mut Json = get(scene_library().data, c"actions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(actions) {
                if command_id(id(at(actions, i))) == e.tool {
                    tip = text(at(actions, i), c"hint".as_ptr().cast_mut());
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    snprintf(
        &raw mut hint as *mut i8,
        size_of::<[i8; 1200]>(),
        c"%s   %s    %.2f x %.2f in    %.0f%%    %d selected\n%s"
            .as_ptr()
            .cast_mut(),
        text(s, c"number".as_ptr().cast_mut()),
        text(s, c"name".as_ptr().cast_mut()),
        b.w,
        b.h,
        100.0f64 * e.zoom,
        selected_count0(e),
        tip,
    );
    write_wide(&mut wide0, fixed_cstr(&hint));
    SetDlgItemTextW(e.owner, 26, &raw mut wide0 as *mut u16);
}

unsafe fn reload_sheet(e: &mut SheetEditor) {
    if e.closed.get() {
        return;
    }
    let h: *mut c_void = e.owner;
    let a: *mut Json = get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut());
    let items: *mut Json = items_of(e);
    let o: *mut Json = primary(e);
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let list: *mut c_void = GetDlgItem(h, 10 + k);
                let top: i32 = (SendMessageW(list, 398u32, 0u64, 0i64) as u32) as i32;
                SendMessageW(list, 11u32, 0u64, 0i64);
                ((SendMessageW(list, 388u32, 0u64, 0i64) as u32) as i32);
                if k == 0 {
                    ((SendMessageW(list, 384u32, 0u64, wide_ptr!("0   Page Template") as i64)
                        as u32) as i32);
                }
                let rows: *mut Json = if k != 0 { items } else { a };
                {
                    let mut i: i32 = 0;
                    while i < count(rows) {
                        {
                            let r: *mut Json = at(rows, i);
                            let mut buf: [i8; 1024] = [0; 1024];
                            let mut w: [u16; 1024] = [0; 1024];
                            if k != 0 {
                                snprintf(
                                    &raw mut buf as *mut i8,
                                    size_of::<[i8; 1024]>(),
                                    c"%s%s   %s".as_ptr().cast_mut(),
                                    if (sheet_hidden(e.layout.as_mut_ptr(), r) as i32) != 0 {
                                        c"(Hidden) ".as_ptr().cast_mut()
                                    } else {
                                        c"".as_ptr().cast_mut()
                                    },
                                    sheet_item_name(r),
                                    if !get(r, c"text".as_ptr().cast_mut()).is_null() {
                                        text(r, c"text".as_ptr().cast_mut())
                                    } else {
                                        text(r, c"title".as_ptr().cast_mut())
                                    },
                                );
                            } else {
                                snprintf(
                                    &raw mut buf as *mut i8,
                                    size_of::<[i8; 1024]>(),
                                    c"%s   %s".as_ptr().cast_mut(),
                                    text(r, c"number".as_ptr().cast_mut()),
                                    text(r, c"name".as_ptr().cast_mut()),
                                );
                            }
                            write_wide(&mut w, fixed_cstr(&buf));
                            ((SendMessageW(list, 384u32, 0u64, (&raw mut w as *mut u16) as i64)
                                as u32) as i32);
                        }
                        i += 1;
                    }
                }
                if top > 0 {
                    ((SendMessageW(list, 407u32, top as u64, 0i64) as u32) as i32);
                }
                if k != 0 {
                    {
                        let mut i: i32 = 0;
                        while i < count(items) {
                            if (i < 2048 && (e.selected[i as usize] as i32) != 0) {
                                ((SendMessageW(list, 389u32, 1u64, i as i64) as u32) as i32);
                            }
                            i += 1;
                        }
                    }
                    if e.item >= 0 {
                        ((SendMessageW(list, 414u32, e.item as u64, 0i64) as u32) as i32);
                    }
                } else {
                    ((SendMessageW(list, 390u32, (e.page + 1) as u64, 0i64) as u32) as i32);
                }
                SendMessageW(list, 11u32, 1u64, 0i64);
                InvalidateRect(list, null_mut::<tagRECT>(), 1);
            }
            k += 1;
        }
    }
    let scaled: bool = (is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    EnableWindow(GetDlgItem(h, 24), scaled as i32);
    ((SendMessageW(
        GetDlgItem(h, 24),
        334u32,
        (if (scaled as i32) != 0 {
            scale_index(o)
        } else {
            (-1i32)
        }) as u64,
        0i64,
    ) as u32) as i32);
    EnableWindow(
        GetDlgItem(h, 19),
        ((o != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(GetDlgItem(h, 20), scaled as i32);
    EnableWindow(GetDlgItem(h, 21), (selected_count0(e) > 0) as i32);
    let mut page_actions: [i32; 6] = [LY_AFTER, LY_COPY, LY_DELETE, LY_UP, LY_DOWN, LY_SHEET_SETUP];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
            EnableWindow(
                GetDlgItem(h, 13 + i),
                page_available(page_actions[i as usize], e.page, count(a)) as i32,
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 39;
        while i <= 41 {
            EnableWindow(GetDlgItem(h, i), (count(a) > 0) as i32);
            i += 1;
        }
    }
    EnableWindow(GetDlgItem(h, 36), (app().doc.get().current > 0) as i32);
    EnableWindow(
        GetDlgItem(h, 37),
        ((app().doc.get().current < app().doc.get().last) as i32),
    );
    CheckDlgButton(h, 38, (if (e.snap as i32) != 0 { 1 } else { 0 }) as u32);
    ((SendMessageW(
        GetDlgItem(h, 35),
        334u32,
        (if e.tool == LY_SELECT {
            0
        } else {
            ((e.tool - LY_TEXT) + 1)
        }) as u64,
        0i64,
    ) as u32) as i32);
    if !e.closed.get() {
        InvalidateRect(e.canvas, null_mut(), 0);
        e.refresh_panels = true;
    }
}

/// # Safety
/// Called by the editor thread with the current document loaded.
pub(crate) unsafe fn with_sheet_layers<T>(read: impl FnOnce(PlanRef<'_>, i32) -> T) -> Option<T> {
    let owner = workspace_find(SHEETS);
    if owner.is_null() || owner != workspace_active() {
        return None;
    }
    let host = workspace_state::<SheetHost>(owner)?;
    host.edit(|e| {
        unsafe { sync_sheet(e, false) };
        read(e.items(), e.item)
    })
}

/// # Safety
/// The optional output slot is writable. The result is borrowed for
/// reading only until the next edit or window message.
#[no_mangle]
pub unsafe extern "C" fn sheet_layer_items(selected: *mut i32) -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    unsafe {
        with_sheet_layers(|items, index| {
            if !selected.is_null() {
                selected.write(index)
            }
            items.as_ptr().cast_mut()
        })
    }
    .unwrap_or(null_mut())
}

/// # Safety
/// The editor owns the active layout and drawing throughout this command.
pub(crate) unsafe fn select_sheet_layer(index: i32, set: Option<&std::ffi::CStr>) -> bool {
    let owner = workspace_find(SHEETS);
    if owner.is_null() || workspace_active() != owner {
        return false;
    }
    let Some(host) = workspace_state::<SheetHost>(owner) else {
        return false;
    };
    // SAFETY: take one exclusive edit and keep the input valid across
    // refresh by copying it into the draft before any call to the UI.
    unsafe {
        host.update(|e| {
            if e.gesture != IDLE {
                return false;
            }
            sync_sheet(e, false);
            if !e.current() || e.item_index(index).is_none() {
                return false;
            }
            if let Some(set) = set {
                if !e.items().at(index).is(c"kind", c"plan")
                    || (!set.is_empty()
                        && PlanRef::from_raw(plan())
                            .field(c"layerSets")
                            .find_id(set)
                            .is_null())
                {
                    return false;
                }
                e.items_edit().at(index).set_text(c"layerSetId", set);
            }
            choose_one(e, index);
            if set.is_some() {
                remember_sheet(e)
            }
            reload_sheet(e);
            true
        })
    }
    .unwrap_or(false)
}

/// # Safety
/// The optional layer set ID must be terminated. The current drawing is
/// live and belongs to this editor thread.
#[no_mangle]
pub unsafe extern "C" fn choose_sheet_layer(index: i32, set_id: *mut i8) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let set = (!set_id.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(set_id) }.to_owned());
    unsafe { select_sheet_layer(index, set.as_deref()) }
}

#[no_mangle]
pub unsafe extern "C" fn title_block_dialog(owner: *mut c_void, block: *mut Json) -> bool {
    let mut title: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Project"),
            path: c"project".as_ptr().cast_mut(),
            label: wide_ptr!("Project"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"address".as_ptr().cast_mut(),
            label: wide_ptr!("Address"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"client".as_ptr().cast_mut(),
            label: wide_ptr!("Client"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"designer".as_ptr().cast_mut(),
            label: wide_ptr!("Designer"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"company".as_ptr().cast_mut(),
            label: wide_ptr!("Company"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"phone".as_ptr().cast_mut(),
            label: wide_ptr!("Phone"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"date".as_ptr().cast_mut(),
            label: wide_ptr!("Date (blank for today)"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"revision".as_ptr().cast_mut(),
            label: wide_ptr!("Revision"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Project"),
            path: c"notes".as_ptr().cast_mut(),
            label: wide_ptr!("Notes"),
            type_: LABEL,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Title Block"),
        target: block,
        fields: &raw mut title as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..Default::default()
    };
    return inspect_settings(&raw mut ui);
}

unsafe fn page_properties(e: &mut SheetEditor, cmd: i32) -> bool {
    let s: *mut Json = page_of(e);
    let layout: *mut Json = e.layout.as_mut_ptr();
    let d: *mut Json = get(layout, c"defaults".as_ptr().cast_mut());
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    if cmd == LY_TITLE || (cmd == LY_PAGE_INFO && e.page < 0) {
        return title_block_dialog(e.owner, get(layout, c"titleBlock".as_ptr().cast_mut()));
    }
    if cmd == LY_SETUP {
        let mut fields: [Setting; 5] = [Setting { page: wide_ptr!("Layout Pages"), path: c"paper".as_ptr().cast_mut(), label: wide_ptr!("Paper size"), type_: CHOICE, initial: 4.0f64, min: 0.0f64, max: 0.0f64, options: c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Layout Pages"), path: c"orientation".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"landscape=Landscape|portrait=Portrait".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Layout Pages"), path: c"strip".as_ptr().cast_mut(), label: wide_ptr!("Title strip"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|right=Right|bottom=Bottom|none=None".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Layout Pages"), path: c"margin".as_ptr().cast_mut(), label: wide_ptr!("Border margin"), type_: PAPER_LENGTH, initial: 0.5f64, min: 0.1f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Layout Pages"), path: c"_note".as_ptr().cast_mut(), label: wide_ptr!("Apply changes to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Every layout page".as_ptr().cast_mut(), ..Default::default() }];
        let draft: *mut Json = copy(d);
        setstr(
            draft,
            c"paper".as_ptr().cast_mut(),
            text(s, c"paper".as_ptr().cast_mut()),
        );
        setstr(
            draft,
            c"orientation".as_ptr().cast_mut(),
            text(s, c"orientation".as_ptr().cast_mut()),
        );
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Drawing Sheet Setup"),
            target: draft,
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
            owner: e.owner,
            ..Default::default()
        };
        let ok: bool = inspect_settings(&raw mut ui);
        if ok {
            let mut resize0: bool = false;
            {
                let mut j: i32 = 0;
                'cycle1: while j < 4 {
                    {
                        let key: *mut i8 = fields[j as usize].path;
                        let value: *mut Json = get(draft, key);
                        if value.is_null()
                            || json_stamp(0u64, value)
                                == json_stamp(0u64, get(if j < 2 { s } else { d }, key))
                        {
                            {
                                j += 1;
                                continue 'cycle1;
                            }
                        }
                        put(d, key, copy(value));
                        resize0 = true;
                        if j < 2 {
                            {
                                let mut i: i32 = 0;
                                while i < count(a) {
                                    put(at(a, i), key, copy(value));
                                    i += 1;
                                }
                            }
                        }
                    }
                    j += 1;
                }
            }
            if resize0 {
                {
                    let mut i: i32 = 0;
                    while i < count(a) {
                        adjust_paper(layout, at(a, i));
                        i += 1;
                    }
                }
                rebuild_master(e);
                adjust_paper(layout, e.master.as_mut_ptr());
                home_sheet(e);
            }
        }
        drop(draft);
        return ok;
    }
    let mut setup: [Setting; 6] = [Setting { page: wide_ptr!("Paper"), path: c"paper".as_ptr().cast_mut(), label: wide_ptr!("Default paper"), type_: CHOICE, initial: 4.0f64, min: 0.0f64, max: 0.0f64, options: c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Paper"), path: c"orientation".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"landscape=Landscape|portrait=Portrait".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Paper"), path: c"apply".as_ptr().cast_mut(), label: wide_ptr!("Apply paper to existing pages"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Paper"), path: c"strip".as_ptr().cast_mut(), label: wide_ptr!("Title strip"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|right=Right|bottom=Bottom|none=None".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Paper"), path: c"margin".as_ptr().cast_mut(), label: wide_ptr!("Margin"), type_: PAPER_LENGTH, initial: 0.5f64, min: 0.1f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Paper"), path: c"border".as_ptr().cast_mut(), label: wide_ptr!("Draw border"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }];
    let mut props: [Setting; 8] = [Setting { page: wide_ptr!("Page"), path: c"name".as_ptr().cast_mut(), label: wide_ptr!("Page title"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"description".as_ptr().cast_mut(), label: wide_ptr!("Description"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"number".as_ptr().cast_mut(), label: wide_ptr!("Page number"), type_: LABEL, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"customNumber".as_ptr().cast_mut(), label: wide_ptr!("Keep custom number"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"inTable".as_ptr().cast_mut(), label: wide_ptr!("Include in page table"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"noMaster".as_ptr().cast_mut(), label: wide_ptr!("Hide page template"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"paper".as_ptr().cast_mut(), label: wide_ptr!("Paper"), type_: CHOICE, initial: 4.0f64, min: 0.0f64, max: 0.0f64, options: c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Page"), path: c"orientation".as_ptr().cast_mut(), label: wide_ptr!("Orientation"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"landscape=Landscape|portrait=Portrait".as_ptr().cast_mut(), ..Default::default() }];
    let defaults: bool = cmd == LY_PAGE_SETUP;
    if !defaults && e.page < 0 {
        return false;
    }
    let o: *mut Json = if (defaults as i32) != 0 { d } else { s };
    let horizontal: bool = is(
        o,
        c"orientation".as_ptr().cast_mut(),
        c"landscape".as_ptr().cast_mut(),
    );
    let mut paper0: [i8; 64] = [0; 64];
    snprintf(
        &raw mut paper0 as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s".as_ptr().cast_mut(),
        text(o, c"paper".as_ptr().cast_mut()),
    );
    let mut number0: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut number0 as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        text(o, c"number".as_ptr().cast_mut()),
    );
    let mut ui: Inspector = Inspector {
        title: if (defaults as i32) != 0 {
            wide_ptr!("Layout Page Setup")
        } else {
            wide_ptr!("Layout Page Information")
        },
        target: o,
        fields: if (defaults as i32) != 0 {
            (&raw mut setup as *mut Setting)
        } else {
            (&raw mut props as *mut Setting)
        },
        count: (if (defaults as i32) != 0 {
            ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32)
        }),
        owner: e.owner,
        ..Default::default()
    };
    if !inspect_settings(&raw mut ui) {
        return false;
    }
    if defaults {
        if flag(o, c"apply".as_ptr().cast_mut()) {
            {
                let mut i: i32 = 0;
                while i < count(a) {
                    {
                        setstr(
                            at(a, i),
                            c"paper".as_ptr().cast_mut(),
                            text(d, c"paper".as_ptr().cast_mut()),
                        );
                        setstr(
                            at(a, i),
                            c"orientation".as_ptr().cast_mut(),
                            text(d, c"orientation".as_ptr().cast_mut()),
                        );
                        adjust_paper(layout, at(a, i));
                    }
                    i += 1;
                }
            }
        }
        unset(o, c"apply".as_ptr().cast_mut());
        rebuild_master(e);
        adjust_paper(layout, e.master.as_mut_ptr());
        home_sheet(e);
    } else {
        if (*text(o, c"number".as_ptr().cast_mut()) as i32) != 0
            && !is(
                o,
                c"number".as_ptr().cast_mut(),
                &raw mut number0 as *mut i8,
            )
        {
            setbool(o, c"customNumber".as_ptr().cast_mut(), true);
        }
        if (*text(o, c"number".as_ptr().cast_mut())) == 0 {
            unset(o, c"customNumber".as_ptr().cast_mut());
        }
        if (*text(o, c"name".as_ptr().cast_mut())) == 0 {
            setstr(o, c"name".as_ptr().cast_mut(), c"Sheet".as_ptr().cast_mut());
        }
        if !is(o, c"paper".as_ptr().cast_mut(), &raw mut paper0 as *mut i8)
            || (horizontal as i32)
                != (is(
                    o,
                    c"orientation".as_ptr().cast_mut(),
                    c"landscape".as_ptr().cast_mut(),
                ) as i32)
        {
            adjust_paper(layout, s);
        }
        renumber(a);
        home_sheet(e);
    }
    return true;
}

unsafe fn layer_display(e: &mut SheetEditor) {
    let mut fields: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Layers"),
            path: c"views".as_ptr().cast_mut(),
            label: wide_ptr!("Layout boxes (views)"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
        Setting {
            page: wide_ptr!("Layers"),
            path: c"schedules".as_ptr().cast_mut(),
            label: wide_ptr!("Schedules and tables"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
        Setting {
            page: wide_ptr!("Layers"),
            path: c"text".as_ptr().cast_mut(),
            label: wide_ptr!("Text and callouts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
        Setting {
            page: wide_ptr!("Layers"),
            path: c"dims".as_ptr().cast_mut(),
            label: wide_ptr!("Dimensions"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
        Setting {
            page: wide_ptr!("Layers"),
            path: c"cad".as_ptr().cast_mut(),
            label: wide_ptr!("CAD lines and shapes"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
        Setting {
            page: wide_ptr!("Layers"),
            path: c"pictures".as_ptr().cast_mut(),
            label: wide_ptr!("Pictures"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Setting::EMPTY
        },
    ];
    let draft: *mut Json = node(OBJECT);
    let hidden: *mut Json = get(e.layout.as_mut_ptr(), c"hidden".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            setbool(draft, str(at(hidden, i)), false);
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Layout Page Display Options"),
        target: draft,
        fields: fields.as_mut_ptr(),
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        owner: e.owner,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let next: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(hidden) {
                {
                    let key: *mut i8 = str(at(hidden, i));
                    let mut known: bool = false;
                    {
                        let mut j: i32 = 0;
                        while (j < ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)) {
                            {
                                let place = &raw mut known;
                                *place = ((*place as i32)
                                    | ((strcmp(key, fields[j as usize].path) == 0) as i32))
                                    != 0;
                                *place
                            };
                            j += 1;
                        }
                    }
                    if (*key as i32) != 0 && !known {
                        push(next, string_value(key));
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)) {
                if !option(draft, fields[i as usize].path, true) {
                    push(next, string_value(fields[i as usize].path));
                }
                i += 1;
            }
        }
        if count(next) != 0 {
            put(e.layout.as_mut_ptr(), c"hidden".as_ptr().cast_mut(), next);
        } else {
            unset(e.layout.as_mut_ptr(), c"hidden".as_ptr().cast_mut());
            drop(next);
        }
    }
    drop(draft);
}

unsafe fn edit_revision(e: &mut SheetEditor, choose: bool) {
    let a: *mut Json = get(e.layout.as_mut_ptr(), c"revisions".as_ptr().cast_mut());
    let sheets: *mut Json = get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut());
    let mut index: i32 = -1i32;
    if choose {
        let rows: *mut Json = node(ARRAY);
        list_row(rows, c"Add revision".as_ptr().cast_mut(), null_mut::<i8>());
        {
            let mut i: i32 = 0;
            while i < count(a) {
                {
                    let r: *mut Json = at(a, i);
                    let mut label: [i8; 1024] = [0; 1024];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"%s   %s   %s".as_ptr().cast_mut(),
                        text(r, c"number".as_ptr().cast_mut()),
                        text(r, c"date".as_ptr().cast_mut()),
                        text(r, c"description".as_ptr().cast_mut()),
                    );
                    let s: *mut Json = find_id(sheets, text(r, c"sheetId".as_ptr().cast_mut()));
                    list_row(
                        rows,
                        &raw mut label as *mut i8,
                        if !s.is_null() {
                            text(s, c"name".as_ptr().cast_mut())
                        } else {
                            c"All pages".as_ptr().cast_mut()
                        },
                    );
                }
                i += 1;
            }
        }
        index = ChoicePrompt::read(
            wide_str!("Layout Revisions"),
            PlanRef::from_raw(rows),
            0,
            wide_str!("Edit"),
        )
        .show(e.owner)
            - 1;
        drop(rows);
        if index < (-1i32) {
            return;
        }
    }
    let mut r: *mut Json = at(a, index);
    let draft: *mut Json = if !r.is_null() { copy(r) } else { node(OBJECT) };
    if r.is_null() {
        if count(a) >= 2048 {
            warning(
                e.owner,
                wide_ptr!("This layout already has 2,048 revisions."),
            );
            drop(draft);
            return;
        }
        let mut time0: _SYSTEMTIME = _SYSTEMTIME::default();
        GetLocalTime(&raw mut time0);
        let mut buf: [i8; 32] = [0; 32];
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 32]>(),
            c"%04u-%02u-%02u".as_ptr().cast_mut(),
            time0.wYear as i32,
            time0.wMonth as i32,
            time0.wDay as i32,
        );
        setstr(draft, c"date".as_ptr().cast_mut(), &raw mut buf as *mut i8);
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 32]>(),
            c"%d".as_ptr().cast_mut(),
            count(a) + 1,
        );
        setstr(
            draft,
            c"number".as_ptr().cast_mut(),
            &raw mut buf as *mut i8,
        );
        if e.page >= 0 {
            setstr(draft, c"sheetId".as_ptr().cast_mut(), id(page_of(e)));
        }
    }
    let pages: *mut Json = node(ARRAY);
    let all: *mut Json = push(pages, node(OBJECT));
    setstr(all, c"id".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    setstr(
        all,
        c"label".as_ptr().cast_mut(),
        c"All pages".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(sheets) {
            {
                let item: *mut Json = push(pages, node(OBJECT));
                setstr(item, c"id".as_ptr().cast_mut(), id(at(sheets, i)));
                setstr(
                    item,
                    c"name".as_ptr().cast_mut(),
                    text(at(sheets, i), c"name".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    let mut fields: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Revision"),
            path: c"number".as_ptr().cast_mut(),
            label: wide_ptr!("Revision number"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Revision"),
            path: c"date".as_ptr().cast_mut(),
            label: wide_ptr!("Date"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Revision"),
            path: c"description".as_ptr().cast_mut(),
            label: wide_ptr!("Description"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Revision"),
            path: c"by".as_ptr().cast_mut(),
            label: wide_ptr!("By"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Revision"),
            path: c"sheetId".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: pages,
        },
        Setting {
            page: wide_ptr!("Revision"),
            path: c"remove".as_ptr().cast_mut(),
            label: wide_ptr!("Delete revision"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Layout Revision"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: (((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
            - ((r == (null_mut::<c_void>() as *mut Json)) as i32)),
        owner: e.owner,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if !r.is_null() && (flag(draft, c"remove".as_ptr().cast_mut()) as i32) != 0 {
            remove_at(a, index);
        } else {
            if r.is_null() {
                r = create(
                    e.layout.as_mut_ptr(),
                    c"revisions".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
            }
            merge_fields(r, draft);
            if (*text(r, c"sheetId".as_ptr().cast_mut())) == 0 {
                unset(r, c"sheetId".as_ptr().cast_mut());
            }
            setstr(
                get(e.layout.as_mut_ptr(), c"titleBlock".as_ptr().cast_mut()),
                c"revision".as_ptr().cast_mut(),
                text(r, c"number".as_ptr().cast_mut()),
            );
        }
    }
    drop(pages);
    drop(draft);
}

/* Layer sets are shared across undo steps. Keep the drawing's original
reference when one disappears, and show how the view is being drawn. */

unsafe fn drawing_layer_options(o: *mut Json) -> *mut Json {
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    let options: *mut Json = node(ARRAY);
    let key: *mut i8 = text(o, c"layerSetId".as_ptr().cast_mut());
    setstr(
        list_row(
            options,
            c"Active layer set".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let set: *mut Json = at(sets, i);
                setstr(
                    list_row(
                        options,
                        text(set, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(set),
                );
            }
            i += 1;
        }
    }
    if (*key as i32) != 0 && find_id(sets, key).is_null() {
        setstr(
            list_row(
                options,
                c"Deleted layer set (using active set)".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            key,
        );
    }
    return options;
}

unsafe fn edit_item(e: &mut SheetEditor, cmd: i32) {
    let o: *mut Json = primary(e);
    if o.is_null() {
        return;
    }
    let two: bool = two_point_item(o);
    let view: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"view3d".as_ptr().cast_mut(),
    );
    let plan0: bool = is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut());
    let elev: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    );
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && cmd != LY_FRAME
    {
        let mut sum: bool = flag(o, c"sumSimilar".as_ptr().cast_mut());
        schedule_options(
            e.owner,
            o,
            text(o, c"scheduleId".as_ptr().cast_mut()),
            &raw mut sum,
        );
        return;
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
        && cmd == LY_EDIT
    {
        edit_note_text(e.owner, o, false);
        return;
    }
    let mut f: [Setting; 32] = [Setting::default(); 32];
    let mut n: i32 = 0;
    let mut tab: *mut u16 = wide_ptr!("Item");
    let layers: *mut Json = (if (plan0 as i32) != 0 {
        drawing_layer_options(o)
    } else {
        null_mut::<Json>()
    });
    let sources: *mut Json = (if (view as i32) != 0 || (elev as i32) != 0 {
        node(ARRAY)
    } else {
        null_mut::<Json>()
    });
    let initial: i32 = if !sources.is_null() {
        drawing_sources(o, sources)
    } else {
        (-1i32)
    };
    if (view as i32) != 0 || (plan0 as i32) != 0 || (elev as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"title".as_ptr().cast_mut(),
            label: wide_ptr!("View title"),
            type_: LABEL,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"showTitle".as_ptr().cast_mut(),
            label: wide_ptr!("Show title"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"border".as_ptr().cast_mut(),
            label: wide_ptr!("Draw border"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        if !sources.is_null() {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"_sourceView".as_ptr().cast_mut(),
                label: wide_ptr!("Source view"),
                type_: CHOICE,
                initial: initial as f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: sources,
            };
        }
        if plan0 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"levelId".as_ptr().cast_mut(),
                label: wide_ptr!("Floor"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: get(plan(), c"levels".as_ptr().cast_mut()),
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"layerSetId".as_ptr().cast_mut(),
                label: wide_ptr!("Layer set"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: layers,
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"mono".as_ptr().cast_mut(),
                label: wide_ptr!("Black and white"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
        if (plan0 as i32) != 0 || (elev as i32) != 0 {
            (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: tab, path: c"scale".as_ptr().cast_mut(), label: wide_ptr!("Scale"), type_: CHOICE, initial: 4.0f64, min: 0.0f64, max: 0.0f64, options: c"1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut(), ..Default::default() };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"cx".as_ptr().cast_mut(),
                label: wide_ptr!("View center X"),
                type_: DISTANCE,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"cy".as_ptr().cast_mut(),
                label: wide_ptr!("View center Y"),
                type_: DISTANCE,
                ..Default::default()
            };
        }
        if view {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"style".as_ptr().cast_mut(),
                label: wide_ptr!("Drawing style"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"image=Live image|lines=Plot lines".as_ptr().cast_mut(),
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"always".as_ptr().cast_mut(),
                label: wide_ptr!("Always update"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
    } else if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"bold".as_ptr().cast_mut(),
            label: wide_ptr!("Bold"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"italic".as_ptr().cast_mut(),
            label: wide_ptr!("Italic"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"underline".as_ptr().cast_mut(),
            label: wide_ptr!("Underline"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"align".as_ptr().cast_mut(),
            label: wide_ptr!("Alignment"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"left=Left|center=Center|right=Right".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"border".as_ptr().cast_mut(),
            label: wide_ptr!("Draw border"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Text color"),
            type_: HEX_COLOR,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"help".as_ptr().cast_mut(),
            label: wide_ptr!("Double-click to edit text"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"%project%   %page%   %sheet_name%   %scale%"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"callout".as_ptr().cast_mut(),
    ) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"circle=Circle|split=Split circle|box=Box|hexagon=Hexagon"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"text".as_ptr().cast_mut(),
            label: wide_ptr!("Main text"),
            type_: LABEL,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"sub".as_ptr().cast_mut(),
            label: wide_ptr!("Lower text"),
            type_: LABEL,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line weight (mm)"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.05f64,
            max: 4.0f64,
            ..Default::default()
        };
    } else if is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) {
        (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: tab, path: c"measure".as_ptr().cast_mut(), label: wide_ptr!("Measure at scale"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|page=Paper inches|1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut(), ..Default::default() };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"offset".as_ptr().cast_mut(),
            label: wide_ptr!("Dimension offset"),
            type_: PAPER_LENGTH,
            initial: 0.375f64,
            min: -100i32 as f64,
            max: 100.0f64,
            ..Default::default()
        };
    } else if is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut()) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"table".as_ptr().cast_mut(),
            label: wide_ptr!("Contents"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"pages=Page index|revisions=Revisions".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"showTitle".as_ptr().cast_mut(),
            label: wide_ptr!("Show title"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
    } else if is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"border".as_ptr().cast_mut(),
            label: wide_ptr!("Draw border"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    } else if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    ) {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Line color"),
            type_: HEX_COLOR,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line weight (mm)"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.05f64,
            max: 4.0f64,
            ..Default::default()
        };
        if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"dash".as_ptr().cast_mut(),
                label: wide_ptr!("Dashed line"),
                type_: CHECK_BOX,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"arrowStart".as_ptr().cast_mut(),
                label: wide_ptr!("Start arrow"),
                type_: CHECK_BOX,
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"arrowEnd".as_ptr().cast_mut(),
                label: wide_ptr!("End arrow"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        } else if !is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: tab,
                path: c"fill".as_ptr().cast_mut(),
                label: wide_ptr!("Fill (blank for none)"),
                type_: HEX_COLOR,
                ..Default::default()
            };
        }
    }
    if !get(o, c"fontSize".as_ptr().cast_mut()).is_null()
        || (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"callout".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut()) as i32) != 0
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"fontSize".as_ptr().cast_mut(),
            label: wide_ptr!("Character height"),
            type_: PAPER_HEIGHT,
            initial: 10.0f64,
            min: 3.0f64,
            max: 144.0f64,
            ..Default::default()
        };
    }
    tab = wide_ptr!("Frame");
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: tab,
        path: c"x".as_ptr().cast_mut(),
        label: wide_ptr!("Left"),
        type_: PAPER_LENGTH,
        initial: 0.0f64,
        min: -5000i32 as f64,
        max: 5000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: tab,
        path: c"y".as_ptr().cast_mut(),
        label: wide_ptr!("Top"),
        type_: PAPER_LENGTH,
        initial: 0.0f64,
        min: -5000i32 as f64,
        max: 5000.0f64,
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: tab,
        path: c"w".as_ptr().cast_mut(),
        label: if (two as i32) != 0 {
            wide_ptr!("Horizontal span")
        } else {
            wide_ptr!("Width")
        },
        type_: PAPER_LENGTH,
        initial: 4.0f64,
        min: if (two as i32) != 0 {
            (-5000i32 as f64)
        } else {
            0.05f64
        },
        max: 5000.0f64,
        ..Default::default()
    };
    if !is(o, c"kind".as_ptr().cast_mut(), c"table".as_ptr().cast_mut())
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"schedule".as_ptr().cast_mut(),
        )
        && !is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut())
    {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: tab,
            path: c"h".as_ptr().cast_mut(),
            label: if (two as i32) != 0 {
                wide_ptr!("Vertical span")
            } else {
                wide_ptr!("Height")
            },
            type_: PAPER_LENGTH,
            initial: 3.0f64,
            min: if (two as i32) != 0 {
                (-5000i32 as f64)
            } else {
                0.05f64
            },
            max: 5000.0f64,
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Layout Item"),
        target: o,
        fields: &raw mut f as *mut Setting,
        count: n,
        owner: e.owner,
        initial_page: if cmd == LY_FRAME {
            tab
        } else {
            null_mut::<u16>()
        },
        ..Default::default()
    };
    let old: *mut Json =
        (if (is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0 {
            find_id(
                get(plan(), c"levels".as_ptr().cast_mut()),
                text(o, c"levelId".as_ptr().cast_mut()),
            )
        } else {
            null_mut::<Json>()
        });
    if inspect_settings(&raw mut ui) {
        if (*text(o, c"fill".as_ptr().cast_mut())) == 0 {
            unset(o, c"fill".as_ptr().cast_mut());
        }
        if !sources.is_null() && !get(o, c"_sourceView".as_ptr().cast_mut()).is_null() {
            let key: *mut i8 = text(o, c"_sourceView".as_ptr().cast_mut());
            if !(strcmp(key, id(at(sources, initial))) == 0) && !find_id(sources, key).is_null() {
                change_drawing_view(o, key, false);
            }
            unset(o, c"_sourceView".as_ptr().cast_mut());
        }
        if (is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0
            && (old.is_null() || !is(o, c"levelId".as_ptr().cast_mut(), id(old)))
        {
            let mut title: [i8; 256] = [0; 256];
            plan_title(old, &raw mut title as *mut i8);
            if (*text(o, c"title".as_ptr().cast_mut())) == 0
                || old.is_null()
                || _stricmp(
                    text(o, c"title".as_ptr().cast_mut()),
                    &raw mut title as *mut i8,
                ) == 0
            {
                plan_title(
                    find_id(
                        get(plan(), c"levels".as_ptr().cast_mut()),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    ),
                    &raw mut title as *mut i8,
                );
                setstr(o, c"title".as_ptr().cast_mut(), &raw mut title as *mut i8);
            }
        }
    }
    drop(layers);
    drop(sources);
}

unsafe fn refresh_primary(e: &mut SheetEditor) {
    if (e.item >= 0
        && e.item < 2048
        && (e.selected[e.item as usize] as i32) != 0
        && !primary(e).is_null())
    {
        return;
    }
    e.item = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items_of(e)) {
            if (i < 2048 && (e.selected[i as usize] as i32) != 0) {
                e.item = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
}

unsafe fn copy_items(e: &mut SheetEditor) -> bool {
    if selected_count0(e) == 0 {
        return false;
    }
    let a: *mut Json = items_of(e);
    let items: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if (i < 2048 && (e.selected[i as usize] as i32) != 0) {
                push(items, copy(at(a, i)));
            }
            i += 1;
        }
    }
    let pictures: *mut Json = copy_sheet_pictures(e.layout.as_mut_ptr(), items);
    if pictures.is_null() {
        drop(items);
        warning(e.owner, wide_ptr!("Could not copy the selection. Check for missing pictures or more than 12 MB of pictures."));
        return false;
    }
    // SAFETY: the selection and its pictures were freshly copied.
    let items = json::Owned::take_root(items);
    let pictures = json::Owned::take_root(pictures);
    let (Some(items), Some(pictures)) = (items, pictures) else {
        return false;
    };
    e.clipboard = items;
    e.clip_images = pictures;
    return true;
}

unsafe fn paste_items(e: &mut SheetEditor, hold: bool) {
    let a: *mut Json = items_of(e);
    if a.is_null() || (*a).kind != ARRAY || count(e.clipboard.as_mut_ptr()) == 0 {
        return;
    }
    if count(a) + count(e.clipboard.as_mut_ptr()) > 2048 {
        warning(e.owner, wide_ptr!("A page can hold up to 2,048 items."));
        return;
    }
    let items: *mut Json = copy(e.clipboard.as_mut_ptr());
    if !paste_sheet_pictures(e.layout.as_mut_ptr(), items, e.clip_images.as_mut_ptr()) {
        drop(items);
        warning(
            e.owner,
            wide_ptr!("These pictures would exceed the layout limit of 256 pictures or 12 MB."),
        );
        return;
    }
    let mut delta: V = v(0.0f64, 0.0f64);
    if !hold && !find_id(a, id(at(items, 0))).is_null() {
        delta = v(0.25f64, 0.25f64);
    }
    choose_one(e, -1i32);
    let mut next: i32 = count(a);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = create(
                    if e.page < 0 {
                        e.layout.as_mut_ptr()
                    } else {
                        page_of(e)
                    },
                    if e.page < 0 {
                        c"master".as_ptr().cast_mut()
                    } else {
                        c"items".as_ptr().cast_mut()
                    },
                    null_mut::<i8>(),
                );
                if o.is_null() || next >= 2048 {
                    break 'cycle1;
                }
                unset(at(items, i), c"id".as_ptr().cast_mut());
                merge_fields(o, at(items, i));
                setxy(o, add(xy(o), delta));
                e.item = {
                    let old = next;
                    next += 1;
                    old
                };
                e.selected[e.item as usize] = true;
            }
            i += 1;
        }
    }
    drop(items);
}

unsafe fn arrange_items(e: &mut SheetEditor, cmd: i32) {
    let a: *mut Json = items_of(e);
    let n: i32 = count(a);
    let total: i32 = selected_count0(e);
    if a.is_null() || (*a).kind != ARRAY || total == 0 || total > n || n > 2048 {
        return;
    }
    if cmd == LY_FRONT || cmd == LY_BACK {
        let reorder: *mut *mut Json =
            (calloc(n as usize, size_of::<*mut Json>()) as *mut *mut Json);
        if reorder.is_null() {
            return;
        }
        let mut pos: i32 = 0;
        {
            let mut pass: i32 = 0;
            while pass < 2 {
                {
                    let sel: bool = ((cmd == LY_FRONT) as i32) == ((pass != 0) as i32);
                    {
                        let mut i: i32 = 0;
                        while i < count(a) {
                            if (e.selected[i as usize] as i32) == (sel as i32) {
                                (*reorder.offset(pos as isize)) = at(a, i);
                                pos += 1;
                            }
                            i += 1;
                        }
                    }
                }
                pass += 1;
            }
        }
        memcpy(
            (*a).child as *mut c_void,
            reorder as *mut c_void,
            ((n as usize) * size_of::<*mut Json>()),
        );
        free(reorder as *mut c_void);
        let index: i32 = if cmd == LY_BACK { 0 } else { (n - total) };
        choose_one(e, index);
        {
            let mut i: i32 = 1;
            while i < total {
                e.selected[(index + i) as usize] = true;
                i += 1;
            }
        }
        return;
    }
    if total < 2 {
        return;
    }
    let mut all: Bounds = Bounds::default();
    let rects: *mut Bounds = (calloc(n as usize, size_of::<Bounds>()) as *mut Bounds);
    if rects.is_null() {
        return;
    }
    let vertical: bool = cmd == LY_SPREAD_V;
    let mut order: [i32; 2048] = [0; 2048];
    let mut k: i32 = 0;
    let mut size: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if e.selected[i as usize] {
                let b: Bounds = sheet_bounds(e.layout.as_mut_ptr(), page_of(e), at(a, i));
                (*rects.offset(i as isize)) = b;
                include(&raw mut all, b.lo);
                include(&raw mut all, b.hi);
                size += if (vertical as i32) != 0 {
                    (b.hi.y - b.lo.y)
                } else {
                    (b.hi.x - b.lo.x)
                };
                let mut j: i32 = {
                    let old = k;
                    k += 1;
                    old
                };
                while j > 0
                    && (if (vertical as i32) != 0 {
                        (((*rects.offset(order[(j - 1) as usize] as isize)).lo.y > b.lo.y) as i32)
                    } else {
                        (((*rects.offset(order[(j - 1) as usize] as isize)).lo.x > b.lo.x) as i32)
                    }) != 0
                {
                    order[j as usize] = order[(j - 1) as usize];
                    j -= 1;
                }
                order[j as usize] = i;
            }
            i += 1;
        }
    }
    let mut pos: f64 = if (vertical as i32) != 0 {
        all.lo.y
    } else {
        all.lo.x
    };
    let gap: f64 = ((if (vertical as i32) != 0 {
        all.hi.y
    } else {
        all.hi.x
    }) - pos
        - size)
        / ((total - 1) as f64);
    {
        let mut j: i32 = 0;
        while j < k {
            {
                let i: i32 = order[j as usize];
                let o: *mut Json = at(a, i);
                let b: Bounds = *rects.offset(i as isize);
                let mut d: V = v(0.0f64, 0.0f64);
                'cases7: {
                    match cmd {
                        LY_LEFT_ALIGN => {
                            d.x = all.lo.x - b.lo.x;
                        }
                        LY_RIGHT_ALIGN => {
                            d.x = all.hi.x - b.hi.x;
                        }
                        LY_TOP_ALIGN => {
                            d.y = all.lo.y - b.lo.y;
                        }
                        LY_BOTTOM_ALIGN => {
                            d.y = all.hi.y - b.hi.y;
                        }
                        LY_CENTER_H => {
                            d.x = ((all.lo.x + all.hi.x) - b.lo.x - b.hi.x) * 0.5f64;
                        }
                        LY_CENTER_V => {
                            d.y = ((all.lo.y + all.hi.y) - b.lo.y - b.hi.y) * 0.5f64;
                        }
                        LY_SPREAD_H => {
                            d.x = pos - b.lo.x;
                            pos += (gap + b.hi.x) - b.lo.x;
                        }
                        LY_SPREAD_V => {
                            d.y = pos - b.lo.y;
                            pos += (gap + b.hi.y) - b.lo.y;
                        }
                        _ => {}
                    }
                }
                setxy(o, add(xy(o), d));
            }
            j += 1;
        }
    }
    free(rects as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SendChoices {
    pub scale: [i8; 16],
    pub style: [i8; 16],
    pub ortho: [i8; 16],
    pub show: bool,
}
thread_local! {
    static LAST_SEND:std::cell::Cell<SendChoices>=std::cell::Cell::new(SendChoices{
        scale:[0;16],style:fixed_text(c"image"),ortho:fixed_text(c"lines"),show:true,
    });
}

unsafe fn view_choices(rows: *mut Json, elevation: bool, insert: bool) {
    if elevation {
        if insert {
            setstr(
                list_row(
                    rows,
                    c"All four exterior elevations".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                c"all".as_ptr().cast_mut(),
            );
        }
        let mut sides: [*mut i8; 4] = [
            c"front".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ];
        let mut names: [*mut i8; 4] = [
            c"Front elevation".as_ptr().cast_mut(),
            c"Rear elevation".as_ptr().cast_mut(),
            c"Left elevation".as_ptr().cast_mut(),
            c"Right elevation".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while i < 4 {
                setstr(
                    list_row(rows, names[i as usize], null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    sides[i as usize],
                );
                i += 1;
            }
        }
    } else {
        if insert {
            setstr(
                list_row(
                    rows,
                    c"Front perspective (whole house)".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                c"front".as_ptr().cast_mut(),
            );
            setstr(
                list_row(
                    rows,
                    c"Rear perspective (whole house)".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                c"rear".as_ptr().cast_mut(),
            );
        }
        setstr(
            list_row(
                rows,
                c"Current 3D view".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"current".as_ptr().cast_mut(),
        );
    }
    let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(cams) {
            {
                let c: *mut Json = at(cams, i);
                if (elevation as i32) != 0
                    && !is(
                        c,
                        c"kind".as_ptr().cast_mut(),
                        c"orthographic".as_ptr().cast_mut(),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut key: [i8; 64] = [0; 64];
                let mut label: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"cam:%d".as_ptr().cast_mut(),
                    i,
                );
                format_utf8!(
                    ((&raw mut label) as *mut i8),
                    size_of::<[i8; 512]>(),
                    c"Saved view: %.460s".as_ptr().cast_mut(),
                    text(c, c"name".as_ptr().cast_mut())
                );
                setstr(
                    list_row(rows, &raw mut label as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
            }
            i += 1;
        }
    }
}

unsafe fn view_source(
    cmd: i32,
    options: *mut Json,
    current: *mut Json,
    recent: &CameraPose,
) -> *mut Json {
    if cmd == LY_PLAN {
        return find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(options, c"levelId".as_ptr().cast_mut()),
        );
    }
    let view: *mut i8 = text(options, c"view".as_ptr().cast_mut());
    if strncmp(view, c"cam:".as_ptr().cast_mut(), 4usize) == 0 {
        return at(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            atoi(view.offset(4isize)),
        );
    }
    if strcmp(view, c"current".as_ptr().cast_mut()) == 0 {
        return if !current.is_null() {
            current
        } else {
            recent.as_ptr()
        };
    }
    return null_mut::<Json>();
}

const LIVE_STYLES: &std::ffi::CStr =
    c"image=Live view, update on demand|always=Live view, always update|lines=Plot lines";
unsafe fn send_options(
    owner: *mut c_void,
    options: *mut Json,
    layout: *mut Json,
    cmd: i32,
    current: *mut Json,
) -> bool {
    let mut last_send = LAST_SEND.get();
    let from_camera: bool = cmd == LY_SEND && !current.is_null();
    let ortho: bool = (from_camera as i32) != 0
        && (is(
            current,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let floor0: bool = cmd == LY_PLAN || (cmd == LY_SEND && !from_camera);
    let elevation: bool = cmd == LY_ELEVATION;
    let title: *mut u16 = if cmd == LY_3D {
        wide_ptr!("Add 3D View")
    } else {
        (if (elevation as i32) != 0 {
            wide_ptr!("Add Elevation View")
        } else {
            wide_ptr!("Send to Layout")
        })
    };
    let sheets: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let pages: *mut Json = node(ARRAY);
    let views: *mut Json = node(ARRAY);
    let mut page0 = find_id(sheets, ACTIVE_SHEET.get().as_mut_ptr());
    if page0.is_null() {
        page0 = at(sheets, 0);
    }
    {
        let mut i: i32 = 0;
        while i < count(sheets) {
            {
                let s: *mut Json = at(sheets, i);
                let mut key: [i8; 32] = [0; 32];
                let mut label: [i8; 640] = [0; 640];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%d".as_ptr().cast_mut(),
                    i,
                );
                format_utf8!(
                    ((&raw mut label) as *mut i8),
                    size_of::<[i8; 640]>(),
                    c"%.80s   %.512s".as_ptr().cast_mut(),
                    text(s, c"number".as_ptr().cast_mut()),
                    text(s, c"name".as_ptr().cast_mut())
                );
                setstr(
                    list_row(pages, &raw mut label as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
                if s == page0 && (cmd == LY_3D || count(get(s, c"items".as_ptr().cast_mut())) == 0)
                {
                    setstr(
                        options,
                        c"page".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    );
                }
            }
            i += 1;
        }
    }
    setstr(
        list_row(pages, c"New page".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"new".as_ptr().cast_mut(),
    );
    if get(options, c"page".as_ptr().cast_mut()).is_null() {
        setstr(
            options,
            c"page".as_ptr().cast_mut(),
            c"new".as_ptr().cast_mut(),
        );
    }
    setbool(options, c"show".as_ptr().cast_mut(), last_send.show);
    let mut fields: [Setting; 8] = [Setting::default(); 8];
    let mut n: i32 = 0;
    let group: *mut u16 = wide_ptr!("Source View");
    if floor0 {
        setstr(options, c"levelId".as_ptr().cast_mut(), level_id());
        setstr(
            options,
            c"layerSetId".as_ptr().cast_mut(),
            text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
        );
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"levelId".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"levels".as_ptr().cast_mut()),
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"layerSetId".as_ptr().cast_mut(),
            label: wide_ptr!("Layer set"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"layerSets".as_ptr().cast_mut()),
        };
    } else if from_camera {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"camera".as_ptr().cast_mut(),
            label: if (ortho as i32) != 0 {
                wide_ptr!("Orthographic view")
            } else {
                wide_ptr!("Camera view")
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(current, c"name".as_ptr().cast_mut()),
            ..Default::default()
        };
        setstr(
            options,
            c"view".as_ptr().cast_mut(),
            c"current".as_ptr().cast_mut(),
        );
    } else {
        view_choices(views, elevation, true);
        setstr(options, c"view".as_ptr().cast_mut(), id(at(views, 0)));
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"view".as_ptr().cast_mut(),
            label: if (elevation as i32) != 0 {
                wide_ptr!("Elevation")
            } else {
                wide_ptr!("3D view")
            },
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: views,
        };
    }
    if !floor0 && !elevation {
        let styles: *mut i8 = if (ortho as i32) != 0 {
            c"lines=Plot lines to scale|image=Live view, update on demand|picture=Static picture"
                .as_ptr()
                .cast_mut()
        } else {
            (if (from_camera as i32) != 0 {
                c"image=Live view, update on demand|always=Live view, always update|lines=Plot lines|picture=Static picture".as_ptr().cast_mut()
            } else {
                (LIVE_STYLES.as_ptr().cast_mut())
            })
        };
        setstr(
            options,
            c"style".as_ptr().cast_mut(),
            if (ortho as i32) != 0 {
                (last_send.ortho.as_mut_ptr())
            } else {
                (last_send.style.as_mut_ptr())
            },
        );
        if !from_camera
            && (is(
                options,
                c"style".as_ptr().cast_mut(),
                c"picture".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            setstr(
                options,
                c"style".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
        }
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Send as"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: styles,
            ..Default::default()
        };
    }
    if (floor0 as i32) != 0 || (elevation as i32) != 0 || (ortho as i32) != 0 {
        let setup: *mut Json = drawing_setup(plan());
        let mut scale: *mut i8 = last_send.scale.as_mut_ptr();
        if (*scale) == 0 || ((ortho as i32) != 0 && strcmp(scale, c"auto".as_ptr().cast_mut()) == 0)
        {
            scale = text(setup, c"scale".as_ptr().cast_mut());
        }
        setstr(
            options,
            c"scale".as_ptr().cast_mut(),
            if (elevation as i32) != 0 {
                c"auto".as_ptr().cast_mut()
            } else {
                scale
            },
        );
        drop(setup);
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"scale".as_ptr().cast_mut(),
            label: wide_ptr!("Drawing scale"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (ortho as i32) != 0 {
                c"1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut()
            } else {
                c"auto=Fit to sheet|1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20".as_ptr().cast_mut()
            },
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: group,
        path: c"page".as_ptr().cast_mut(),
        label: wide_ptr!("Send to layout page"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: pages,
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: group,
        path: c"show".as_ptr().cast_mut(),
        label: wide_ptr!("Show page after sending"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    if cmd != LY_3D {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: group,
            path: c"tip".as_ptr().cast_mut(),
            label: wide_ptr!("Position"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Click to place a single view on the page. Esc keeps the suggested position."
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: title,
        target: options,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: owner,
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        let values = PlanRef::from_raw(options);
        if floor0 || ortho {
            last_send.scale = fixed_text(values.text(c"scale"));
        }
        if from_camera {
            let style = fixed_text(values.text(c"style"));
            if ortho {
                last_send.ortho = style;
            } else {
                last_send.style = style;
            }
        }
        last_send.show = values.flag(c"show");
        LAST_SEND.set(last_send);
    }
    drop(views);
    drop(pages);
    return ok;
}

unsafe fn send_layout_view(owner: *mut c_void, cmd: i32, editing: Option<&mut SheetEditor>) {
    let Some(start) = DocumentMark::capture() else {
        return;
    };
    let mut layout: *mut Json = layout_draft(plan());
    if layout.is_null() {
        warning(
            owner,
            wide_ptr!("This project's layout data is incomplete."),
        );
        return;
    }
    let options: *mut Json = node(OBJECT);
    let mut pose = if matches!(cmd, LY_SEND | LY_3D) && app().view.get() != PLAN_VIEW {
        let mut camera = unsafe { captured_camera() };
        let saved = unsafe { PlanRef::from_raw(current_camera()) };
        if saved.is_null() {
            let label = camera_name(camera.view());
            camera.edit().set_text(c"name", label);
        } else {
            camera.edit().set_text(c"id", saved.id());
            camera.edit().set_text(c"name", saved.text(c"name"));
        }
        Some(camera)
    } else {
        None
    };
    let current = pose.as_mut().map_or(null_mut(), json::Owned::as_mut_ptr);
    'to_done: {
        if !send_options(owner, options, layout, cmd, current)
            || !start.current()
            || editing.as_ref().is_some_and(|e| e.closed.get())
        {
            break 'to_done;
        }
        let show: bool = flag(options, c"show".as_ptr().cast_mut());
        let mut kind: i32 = if cmd == LY_SEND {
            (if !current.is_null() { LY_3D } else { LY_PLAN })
        } else {
            cmd
        };
        if !current.is_null()
            && cmd == LY_SEND
            && (is(
                current,
                c"kind".as_ptr().cast_mut(),
                c"orthographic".as_ptr().cast_mut(),
            ) as i32)
                != 0
            && (is(
                options,
                c"style".as_ptr().cast_mut(),
                c"lines".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            kind = LY_ELEVATION;
        }
        let sheets: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
        let recent = recent_camera();
        let source = view_source(kind, options, current, &recent);
        let add: bool = is(
            options,
            c"page".as_ptr().cast_mut(),
            c"new".as_ptr().cast_mut(),
        );
        let all: bool = kind == LY_ELEVATION
            && (is(
                options,
                c"view".as_ptr().cast_mut(),
                c"all".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        let index: i32 = if (add as i32) != 0 {
            count(sheets)
        } else {
            atoi(text(options, c"page".as_ptr().cast_mut()))
        };
        let s: *mut Json = if (add as i32) != 0 {
            insert_sheet(layout, index, at(sheets, index - 1), false)
        } else {
            at(sheets, index)
        };
        if s.is_null() {
            warning(owner, wide_ptr!("This layout already has 128 pages."));
            break 'to_done;
        }
        if add {
            let mut title: [i8; 256] = [0; 256];
            plan_title(
                if kind == LY_PLAN {
                    source
                } else {
                    null_mut::<Json>()
                },
                &raw mut title as *mut i8,
            );
            setstr(
                s,
                c"name".as_ptr().cast_mut(),
                if kind == LY_PLAN {
                    (&raw mut title as *mut i8)
                } else {
                    (if kind == LY_ELEVATION {
                        c"Elevations".as_ptr().cast_mut()
                    } else {
                        c"3D Views".as_ptr().cast_mut()
                    })
                },
            );
        }
        let items: *mut Json = get(s, c"items".as_ptr().cast_mut());
        if count(items) > 2048 - (if (all as i32) != 0 { 4 } else { 1 }) {
            warning(owner, wide_ptr!("A page can hold up to 2,048 items."));
            break 'to_done;
        }
        let cursor_guard = WaitCursor::enter();
        let mut ok: bool = false;
        if all {
            ok = sheet_elevations(
                layout,
                s,
                if (is(
                    options,
                    c"scale".as_ptr().cast_mut(),
                    c"auto".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    (-1i32)
                } else {
                    scale_index(options)
                },
            );
        } else {
            let o: *mut Json = send_sheet_view(layout, s, kind, source, options);
            ok = (o != (null_mut::<c_void>() as *mut Json));
            if !o.is_null() {
                free_position(layout, s, o);
            }
        }
        std::mem::drop(cursor_guard);
        if !ok {
            warning(
                owner,
                if (is(
                    options,
                    c"style".as_ptr().cast_mut(),
                    c"picture".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    wide_ptr!(
                        "Could not capture the view. Check the layout picture limit of 12 MB."
                    )
                } else {
                    wide_ptr!("Could not place the view. Check the source drawing and page size.")
                },
            );
            break 'to_done;
        }
        if !apply_layout(plan(), layout) {
            warning(
                owner,
                wide_ptr!("The view could not be added to this layout."),
            );
            break 'to_done;
        }
        layout = null_mut::<Json>();
        if !commit_action(app().doc.as_ptr(), c"Send to Layout".as_ptr().cast_mut()) {
            select_one(null_mut::<Json>());
            refresh();
            warning(
                owner,
                if !app().doc.get().edit_error.is_null() {
                    app().doc.get().edit_error
                } else {
                    wide_ptr!("The view could not be sent to the layout.")
                },
            );
            break 'to_done;
        }
        let key = PlanRef::from_raw(plan())
            .property(c"layout.sheets")
            .at(index)
            .id()
            .to_owned();
        let saved = DrawingMark::capture();
        refresh();
        if !saved.is_some_and(DrawingMark::current)
            || editing.as_ref().is_some_and(|e| e.closed.get())
        {
            break 'to_done;
        }
        if show {
            if !present_sheet(&key, editing, Some((all, cmd))) {
                warning(
                    owner,
                    wide_ptr!("The view was saved. Close an unused tab to open the layout."),
                );
                break 'to_done;
            }
        } else {
            SetWindowTextW(app().status.get(), wide_ptr!("View sent to layout."));
        }
    }
    drop(layout);
    drop(options);
}

unsafe fn drawing_sources(o: *mut Json, rows: *mut Json) -> i32 {
    let elevation: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    );
    if is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                setstr(
                    list_row(
                        rows,
                        text(at(levels, i), c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(at(levels, i)),
                );
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                if is(o, c"levelId".as_ptr().cast_mut(), id(at(rows, i))) {
                    return i;
                }
                i += 1;
            }
        }
        return -1i32;
    }
    if !elevation
        && (!get(o, c"pose".as_ptr().cast_mut()).is_null()
            || (*text(o, c"imageId".as_ptr().cast_mut()) as i32) != 0)
    {
        setstr(
            list_row(rows, c"Captured view".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"captured".as_ptr().cast_mut(),
        );
    }
    view_choices(rows, elevation, false);
    let linked: bool = (*text(o, c"cameraId".as_ptr().cast_mut()) as i32) != 0;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let key: *mut i8 = id(at(rows, i));
                if !linked
                    && (if (elevation as i32) != 0 {
                        (is(o, c"side".as_ptr().cast_mut(), key) as i32)
                    } else {
                        ((strcmp(key, c"captured".as_ptr().cast_mut()) == 0) as i32)
                    }) != 0
                {
                    return i;
                }
                if (linked as i32) != 0
                    && strncmp(key, c"cam:".as_ptr().cast_mut(), 4usize) == 0
                    && (is(
                        o,
                        c"cameraId".as_ptr().cast_mut(),
                        id(at(
                            get(plan(), c"cameras".as_ptr().cast_mut()),
                            atoi(key.offset(4isize)),
                        )),
                    ) as i32)
                        != 0
                {
                    return i;
                }
            }
            i += 1;
        }
    }
    if linked {
        setstr(
            list_row(
                rows,
                c"Deleted saved view".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"missing".as_ptr().cast_mut(),
        );
        return count(rows) - 1;
    }
    return -1i32;
}

unsafe fn change_drawing_view(o: *mut Json, key: *mut i8, fit: bool) {
    if (*key) == 0 || strcmp(key, c"missing".as_ptr().cast_mut()) == 0 {
        return;
    }
    let elevation: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    );
    let current: bool = strcmp(key, c"current".as_ptr().cast_mut()) == 0;
    let captured: bool = strcmp(key, c"captured".as_ptr().cast_mut()) == 0;
    let cameras: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    let old: *mut Json = find_id(cameras, text(o, c"cameraId".as_ptr().cast_mut()));
    let recent = recent_camera();
    let source: *mut Json = (if current {
        recent.as_ptr()
    } else {
        (if strncmp(key, c"cam:".as_ptr().cast_mut(), 4usize) == 0 {
            at(cameras, atoi(key.offset(4isize)))
        } else {
            null_mut::<Json>()
        })
    });
    let title: *mut i8 = text(o, c"title".as_ptr().cast_mut());
    let automatic: bool = (*title) == 0
        || (!old.is_null() && _stricmp(title, text(old, c"name".as_ptr().cast_mut())) == 0)
        || ((elevation as i32) != 0
            && (*text(o, c"side".as_ptr().cast_mut()) as i32) != 0
            && _stricmp(title, elevation_title(text(o, c"side".as_ptr().cast_mut()))) == 0)
        || (!elevation
            && (_stricmp(title, c"3D View".as_ptr().cast_mut()) == 0
                || _stricmp(title, c"Rear Perspective".as_ptr().cast_mut()) == 0
                || _stricmp(title, c"Front Perspective".as_ptr().cast_mut()) == 0
                || _stricmp(
                    title,
                    text(
                        get(o, c"pose".as_ptr().cast_mut()),
                        c"name".as_ptr().cast_mut(),
                    ),
                ) == 0));
    unset(o, c"cameraId".as_ptr().cast_mut());
    unset(o, c"side".as_ptr().cast_mut());
    if !captured {
        unset(o, c"imageId".as_ptr().cast_mut());
        unset(o, c"pose".as_ptr().cast_mut());
        if current {
            let mut pose = unsafe { PlanRef::from_raw(source) }
                .duplicate()
                .unwrap_or_else(|| unsafe { captured_camera() });
            pose.edit().unset(c"id");
            unsafe { PlanEdit::from_raw(o) }.replace(c"pose", pose);
        } else if !source.is_null() {
            link_sheet_camera(o, source);
        } else if elevation {
            setstr(o, c"side".as_ptr().cast_mut(), key);
        }
    }
    if automatic {
        let name: *mut i8 = if !source.is_null() && !current {
            text(source, c"name".as_ptr().cast_mut())
        } else {
            (if (elevation as i32) != 0 {
                elevation_title(key)
            } else {
                c"3D View".as_ptr().cast_mut()
            })
        };
        setstr(o, c"title".as_ptr().cast_mut(), name);
    }
    if fit {
        refit_box(o);
    }
}

unsafe fn relink_view(e: &mut SheetEditor) {
    let o: *mut Json = primary(e);
    let floor0: bool = is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut());
    if !floor0
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        )
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"view3d".as_ptr().cast_mut(),
        )
    {
        return;
    }
    let rows: *mut Json = node(ARRAY);
    let start: i32 = drawing_sources(o, rows);
    let index: i32 = ChoicePrompt::read(
        wide_str!("Choose a View"),
        PlanRef::from_raw(rows),
        if start < 0 { 0 } else { start },
        wide_str!("Choose"),
    )
    .show(e.owner);
    if index >= 0 && index != start {
        let key: *mut i8 = id(at(rows, index));
        if floor0 {
            let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
            let mut title: [i8; 256] = [0; 256];
            plan_title(
                find_id(levels, text(o, c"levelId".as_ptr().cast_mut())),
                &raw mut title as *mut i8,
            );
            if (*text(o, c"title".as_ptr().cast_mut())) == 0
                || _stricmp(
                    text(o, c"title".as_ptr().cast_mut()),
                    &raw mut title as *mut i8,
                ) == 0
            {
                plan_title(find_id(levels, key), &raw mut title as *mut i8);
                setstr(o, c"title".as_ptr().cast_mut(), &raw mut title as *mut i8);
            }
            setstr(o, c"levelId".as_ptr().cast_mut(), key);
            refit_box(o);
        } else {
            change_drawing_view(o, key, true);
        }
    }
    drop(rows);
}

unsafe fn add_table(e: &mut SheetEditor) {
    let mut sum: bool = false;
    let key: *mut i8 = choose_schedule(e.owner, &raw mut sum);
    if key.is_null() {
        return;
    }
    let a: *mut Json = items_of(e);
    let sheets: *mut Json = get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut());
    let start: i32 = count(sheets);
    let n: i32 = count(a);
    if n >= 2048 {
        warning(e.owner, wide_ptr!("A page can hold up to 2,048 items."));
        return;
    }
    if e.page < 0 {
        let o: *mut Json = create(
            e.layout.as_mut_ptr(),
            c"master".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"schedule".as_ptr().cast_mut(),
        );
        setstr(o, c"scheduleId".as_ptr().cast_mut(), key);
        setbool(o, c"sumSimilar".as_ptr().cast_mut(), sum);
        setnum(o, c"fontSize".as_ptr().cast_mut(), 9.0f64);
        setbool(o, c"showTitle".as_ptr().cast_mut(), true);
        setxy(o, v(1.0f64, 1.0f64));
        let t: *mut Json = schedule_content(plan(), o);
        if t.is_null() || (flag(t, c"limited".as_ptr().cast_mut()) as i32) != 0 {
            remove_at(a, n);
            warning(
                e.owner,
                wide_ptr!("This schedule is unavailable or too large."),
            );
            return;
        }
        setstr(
            o,
            c"title".as_ptr().cast_mut(),
            text(t, c"title".as_ptr().cast_mut()),
        );
        let size: V = schedule_dimensions(t, o, true);
        setnum(o, c"w".as_ptr().cast_mut(), size.x);
        setnum(o, c"h".as_ptr().cast_mut(), size.y);
        free_position(e.layout.as_mut_ptr(), page_of(e), o);
    } else if !schedule_on_sheets(e.layout.as_mut_ptr(), e.page, key, sum) {
        warning(
            e.owner,
            wide_ptr!(
                "The schedule does not fit on these pages. Check the paper size and page count."
            ),
        );
        return;
    } else if count(a) == n && count(sheets) > start {
        switch_sheet(e, e.page + 1);
    }
    let last = e.items().count() - 1;
    choose_one(e, last);
}

unsafe fn add_picture(e: &mut SheetEditor) {
    let path: *mut u16 = select_path(false, null_mut::<u16>(), picture_filter());
    if path.is_null() {
        return;
    }
    let added: bool = layout_picture(e.layout.as_mut_ptr(), page_of(e), path, v(1.0f64, 1.0f64));
    free(path as *mut c_void);
    if !added {
        warning(
            e.owner,
            wide_ptr!(
                "Could not load the picture. Check the format and the 12 MB layout picture limit."
            ),
        );
        return;
    }
    let last = e.items().count() - 1;
    choose_one(e, last);
    free_position(e.layout.as_mut_ptr(), page_of(e), primary(e));
}

unsafe fn zoom_at(e: &mut SheetEditor, factor: f64, pos: V) {
    let mut r: tagRECT = tagRECT::default();
    GetClientRect(e.canvas, &raw mut r);
    let fit: f64 = fit_density(r, sheet_frame(e.layout.as_mut_ptr(), page_of(e)));
    let z: f64 = clamp(e.zoom * fit * factor, 4.0f64, 600.0f64) / fit;
    let center: V = v((r.right as f64) * 0.5f64, (r.bottom as f64) * 0.5f64);
    let shift: V = sub(pos, center);
    e.offset = sub(shift, mul(sub(shift, e.offset), z / e.zoom));
    e.zoom = z;
    InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
}

unsafe fn zoom_center(e: &mut SheetEditor, factor: f64) {
    let mut r: tagRECT = tagRECT::default();
    GetClientRect(e.canvas, &raw mut r);
    zoom_at(
        e,
        factor,
        v((r.right as f64) * 0.5f64, (r.bottom as f64) * 0.5f64),
    );
}

unsafe fn action(e: &mut SheetEditor, cmd: i32) {
    if cmd == 0 || e.gesture != IDLE {
        return;
    }
    let layout: *mut Json = e.layout.as_mut_ptr();
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let items: *mut Json = items_of(e);
    let o: *mut Json = primary(e);
    let index: i32 = e.page;
    let h: *mut c_void = e.owner;
    if cmd != LY_ZOOM_IN && cmd != LY_ZOOM_OUT && cmd != LY_FIT {
        e.arming = false;
        e.placing = false;
    }
    if (cmd >= LY_TEXT && cmd <= LY_REVISIONS) || cmd == LY_SELECT {
        e.tool = cmd;
        choose_one(e, -1i32);
        reload_sheet(e);
        if !e.closed.get() {
            SetFocus(e.canvas);
        }
        return;
    }
    if cmd >= LY_LEFT_ALIGN && cmd <= LY_SPREAD_V {
        arrange_items(e, cmd);
    } else {
        'cases1: {
            match cmd {
LY_ZOOM_IN | LY_ZOOM_OUT => {
zoom_center(e,  if  cmd == LY_ZOOM_IN  { 1.25f64 } else { 0.8f64 } );
return;
},
LY_FIT => {
home_sheet(e);
InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
return;
},
LY_UNDO | LY_REDO => {
if travel( app().doc.as_ptr() ,  if  cmd == LY_UNDO  { (-1i32) } else { 1 } ) {
select_one(null_mut::<Json>());
sync_sheet(e, true);
refresh();
}
reload_sheet(e);
return;
},
LY_NEW => {
if   count(a) != 0  ||  count(get(layout, c"master".as_ptr().cast_mut())) != 0   {
let choice: i32 = native_prompt(h, wide_ptr!("Replace this layout with a blank page? Choose No to keep the current pages."), wide_ptr!("New Layout"),  ((3 | 32) | 256) as u32 );
if  choice != 6  {
return;
}
put(layout, c"sheets".as_ptr().cast_mut(), node(ARRAY));
put(layout, c"revisions".as_ptr().cast_mut(), node(ARRAY));
put(layout, c"master".as_ptr().cast_mut(), node(ARRAY));
}
new_sheet(layout, false);
switch_sheet(e, 0);
},
LY_AFTER | LY_BEFORE | LY_COPY => {
{
if   index < 0  &&  cmd == LY_COPY   {
return;
}
let dest: i32 = (if  index < 0  { (if  cmd == LY_BEFORE  { 0 } else { count(a) }) } else { (index + ((cmd != LY_BEFORE) as i32)) });
let reference: *mut Json = at(a,  if  cmd == LY_BEFORE  { dest } else { index } );
if  insert_sheet(layout, dest, reference,  cmd == LY_COPY ) .is_null() {
warning(h, wide_ptr!("This layout already has 128 pages."));
return;
}
switch_sheet(e, dest);
break 'cases1;
}
},
LY_DELETE => {
if    index >= 0  &&  native_prompt(h, wide_ptr!("Remove this page, its items and its page-specific revisions?"), wide_ptr!("Remove Page"),  ((4 | 256) | 32) as u32 ) == 6   &&  (delete_sheet(layout, index) as i32) != 0   {
switch_sheet(e, index);
}
},
LY_UP | LY_DOWN => {
{
let to: i32 =  index + (if  cmd == LY_UP  { (-1i32) } else { 1 }) ;
if move_sheet(PlanEdit::from_raw(layout), index, to) {
switch_sheet(e, to);
}
break 'cases1;
}
},
LY_CHANGE => {
{
let next: i32 = choose_page(h, layout, e.page, true);
if  next >= (-1i32)  {
switch_sheet(e, next);
}
break 'cases1;
}
},
LY_MASTER => {
switch_sheet(e,  if  index >= 0  { (-1i32) } else { 0 } );
},
LY_PREV | LY_NEXT => {
switch_sheet(e,  index + (if  cmd == LY_PREV  { (-1i32) } else { 1 }) );
},
LY_RENUMBER => {
if  native_prompt(h, wide_ptr!("Renumber all pages in order using the first page prefix? This also resets custom page numbers."), wide_ptr!("Renumber Pages"),  ((4 | 32) | 256) as u32 ) == 6  {
number_all(a);
}
},
LY_DEFAULTS => {
{
let choice: i32 =  if  count(a) != 0  { native_prompt(h, wide_ptr!("Replace existing pages and revisions with the default set? Choose No to append the set."), wide_ptr!("Create Default Pages"),  ((3 | 256) | 32) as u32 ) } else { 6 } ;
if  choice == 2  {
return;
}
let first: i32 =  if  choice == 6  { 0 } else { count(a) } ;
let cursor_guard=WaitCursor::enter();
let ok: bool = default_pages(layout,  choice == 6 );
std::mem::drop(cursor_guard);
if !ok {
warning(h, wide_ptr!("Could not create all pages. Check that the plan has drawable objects and room for the new pages."));
return;
}
switch_sheet(e, first);
break 'cases1;
}
},
LY_TITLE | LY_PAGE_INFO | LY_SETUP | LY_PAGE_SETUP | LY_SHEET_SETUP => {
page_properties(e, cmd);
},
LY_DISPLAY => {
layer_display(e);
{
let mut i: i32 = 0;
while  i < count(items)  {
if ( i < 2048  &&  (sheet_hidden(layout, at(items, i)) as i32) != 0 ) {
e.selected[i as usize] = false;
}
i += 1;
}
}
refresh_primary(e);
},
LY_SEND | LY_PLAN | LY_3D | LY_ELEVATION => {
send_layout_view(e.owner,cmd,Some(e));
return;
},
LY_RELINK => {
relink_view(e);
},
LY_IMAGE => {
add_picture(e);
},
LY_REPLACE => {
{
let path: *mut u16 = (if  (is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) as i32) != 0  { select_path(false, null_mut::<u16>(), picture_filter()) } else { null_mut::<u16>() });
if  ! path .is_null() && !replace_layout_picture(layout, o, path)  {
warning(h, wide_ptr!("Could not replace the picture. Check the format and the 12 MB layout picture limit."));
}
free( path as *mut c_void );
break 'cases1;
}
},
LY_TABLE_CONTENT | LY_TABLE_FIT => {
{
if !is(o, c"kind".as_ptr().cast_mut(), c"schedule".as_ptr().cast_mut()) {
return;
}
let draft: *mut Json = copy(o);
if  cmd == LY_TABLE_CONTENT  {
let mut sum: bool = flag(o, c"sumSimilar".as_ptr().cast_mut());
let key: *mut i8 = choose_schedule(h,  &raw mut sum );
if  key .is_null() {
drop(draft);
return;
}
if !is(o, c"scheduleId".as_ptr().cast_mut(), key) {
unset(draft, c"spec".as_ptr().cast_mut());
unset(draft, c"rowFrom".as_ptr().cast_mut());
unset(draft, c"rowTo".as_ptr().cast_mut());
}
setstr(draft, c"scheduleId".as_ptr().cast_mut(), key);
setbool(draft, c"sumSimilar".as_ptr().cast_mut(), sum);
}
else {
unset(draft, c"w".as_ptr().cast_mut());
}
let table: *mut Json = schedule_content(plan(), draft);
if   table .is_null() ||  (flag(table, c"limited".as_ptr().cast_mut()) as i32) != 0   {
warning(h, wide_ptr!("This schedule is unavailable or too large."));
drop(draft);
return;
}
setstr(draft, c"title".as_ptr().cast_mut(), text(table, c"title".as_ptr().cast_mut()));
if  cmd == LY_TABLE_FIT  {
let dim: V = schedule_dimensions(table, draft, true);
let columns: i32 = schedule_columns(table, draft);
setnum(draft, c"w".as_ptr().cast_mut(), clamp( ( dim .x -  0.25f64 * ((columns - 1) as f64) ) / (columns as f64) , 0.1f64, 240.0f64));
}
setnum(draft, c"h".as_ptr().cast_mut(),  schedule_dimensions(table, draft, true) .y);
(* (*items).child .offset(e.item as isize)) = draft;
drop(o);
break 'cases1;
}
},
LY_SCHEDULE => {
add_table(e);
},
LY_UPDATE | LY_LIVE | LY_PLOTS | LY_REFRESH_ONE => {
{
let cursor_guard=WaitCursor::enter();
let updated=if cmd==LY_REFRESH_ONE{
    refresh_sheet_plot(PlanRef::from_raw(o))
}else{
    update_sheet_plots(PlanRef::from_raw(layout),cmd)
};
if !updated {
warning(h, wide_ptr!("One or more views could not be updated. Check their camera links."));
}
std::mem::drop(cursor_guard);
break 'cases1;
}
},
LY_REVISION | LY_REVISIONS_EDIT => {
edit_revision(e,  cmd == LY_REVISIONS_EDIT );
},
LY_PREVIEW => {
{
let mut preview: Preview = Preview { layout: layout, page:  if  index < 0  { 0 } else { index } , ..Default::default() };
if  count(a) != 0  {
native_dialog( app().instance.get(),  ( 211u16  as u64) as *mut u16 , h,  preview_dialog ,   &raw mut preview  as i64 );
}
else {
quick_output(h, LY_PREVIEW);
}
return;
}
},
LY_PRINT | PRINT_PLAN | LY_PDF | LY_SHEET_PDF | PDF_FILE => {
sheet_output(h, layout, index,   cmd != LY_PRINT  &&  cmd != PRINT_PLAN  ,  cmd == LY_SHEET_PDF );
return;
},
LY_EDIT | LY_PROPERTIES | LY_FRAME => {
edit_item(e, cmd);
},
LY_REFIT => {
refit_box(o);
},
LY_CENTER_VIEW => {
{
let b: Bounds =  if  (is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32) != 0  { sheet_plan_extent(o) } else { plot_extent(o) } ;
if  b .valid {
setnum(o, c"cx".as_ptr().cast_mut(),  (  b .lo .x +   b .hi .x) * 0.5f64 );
setnum(o, c"cy".as_ptr().cast_mut(),  (  b .lo .y +   b .hi .y) * 0.5f64 );
}
break 'cases1;
}
},
LY_COPY_ITEMS => {
copy_items(e);
return;
},
LY_DUP_ITEMS | PASTE_HOLD | LY_PASTE => {
if   cmd == LY_DUP_ITEMS  && !copy_items(e)  {
return;
}
paste_items(e,  cmd == PASTE_HOLD );
},
LY_CUT | LY_REMOVE => {
if   cmd == LY_CUT  && !copy_items(e)  {
return;
}
{
let mut i: i32 =  count(items) - 1 ;
while  i >= 0  {
if ( i < 2048  &&  ( e.selected[i as usize]  as i32) != 0 ) {
remove_at(items, i);
}
i -= 1;
}
}
choose_one(e,  -1i32 );
},
LY_ALL => {
choose_one(e,  -1i32 );
{
let mut i: i32 = 0;
while  i < count(items)  {
if   i < 2048  && !sheet_hidden(layout, at(items, i))  {
e.selected[i as usize] = true;
}
i += 1;
}
}
refresh_primary(e);
},
LY_FRONT | LY_BACK => {
arrange_items(e, cmd);
},
_ => {
return;
},

}
        }
    }
    remember_sheet(e);
    reload_sheet(e);
}

unsafe fn pop_command(m: *mut c_void, cmd: i32, caption: *mut u16, enabled: bool) {
    let mut w: [u16; 256] = [0; 256];
    if cmd == 0 {
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
        return;
    }
    if caption.is_null() {
        wide_source(&mut w, action_name(cmd));
    }
    AppendMenuW(
        m,
        (0 | (if (enabled as i32) != 0 { 0 } else { 1 })) as u32,
        cmd as u64,
        if !caption.is_null() {
            caption
        } else {
            (&raw mut w as *mut u16)
        },
    );
}

unsafe fn page_popup(m: *mut c_void, e: &mut SheetEditor) {
    let n: i32 = count(get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut()));
    pop_command(
        m,
        LY_MASTER,
        if e.page < 0 {
            wide_ptr!("Return to pages")
        } else {
            null_mut::<u16>()
        },
        n > 0 || e.page >= 0,
    );
    pop_command(m, LY_CHANGE, null_mut::<u16>(), n > 0);
    pop_command(
        m,
        LY_SHEET_SETUP,
        wide_ptr!("Page information..."),
        e.page >= 0,
    );
    pop_command(m, 0, null_mut::<u16>(), false);
    let mut cmds: [i32; 10] = [
        LY_AFTER,
        LY_BEFORE,
        LY_COPY,
        LY_DELETE,
        LY_UP,
        LY_DOWN,
        LY_RENUMBER,
        0,
        LY_REVISION,
        LY_REVISIONS_EDIT,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 10]>() / size_of::<i32>()) as i32)) {
            {
                let cmd: i32 = cmds[i as usize];
                let enabled: bool = page_available(cmd, e.page, n);
                pop_command(
                    m,
                    cmd,
                    if cmd == LY_REVISIONS_EDIT {
                        wide_ptr!("Manage revisions...")
                    } else {
                        null_mut::<u16>()
                    },
                    enabled,
                );
            }
            i += 1;
        }
    }
    pop_command(m, 0, null_mut::<u16>(), false);
    pop_command(m, LY_SHEET_PDF, null_mut::<u16>(), e.page >= 0);
}

unsafe fn view_popup(m: *mut c_void, e: &mut SheetEditor) {
    let mut cmds: [i32; 8] = [
        LY_PLAN,
        LY_3D,
        LY_ELEVATION,
        LY_SEND,
        0,
        LY_UPDATE,
        LY_LIVE,
        LY_PLOTS,
    ];
    let n: i32 = count(get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 8]>() / size_of::<i32>()) as i32)) {
            pop_command(
                m,
                cmds[i as usize],
                null_mut::<u16>(),
                page_available(cmds[i as usize], e.page, n),
            );
            i += 1;
        }
    }
}

unsafe fn popup(e: &mut SheetEditor, button: i32, mut point0: tagPOINT) {
    let menu: *mut c_void = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let o: *mut Json = primary(e);
    let n: i32 = selected_count0(e);
    let linked: bool = (is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"view3d".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if button == 12 {
        page_popup(menu, e);
    } else if button == 32 {
        view_popup(menu, e);
    } else {
        if !o.is_null() {
            pop_command(menu, LY_EDIT, wide_ptr!("Edit...\tEnter"), true);
            pop_command(
                menu,
                LY_PROPERTIES,
                wide_ptr!("Properties...\tCtrl+E"),
                true,
            );
            pop_command(menu, LY_FRAME, wide_ptr!("Position and size..."), true);
            if is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) {
                pop_command(menu, LY_REPLACE, wide_ptr!("Replace picture..."), true);
            }
            if is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"schedule".as_ptr().cast_mut(),
            ) {
                pop_command(
                    menu,
                    LY_TABLE_CONTENT,
                    wide_ptr!("Choose schedule..."),
                    true,
                );
                pop_command(menu, LY_TABLE_FIT, wide_ptr!("Fit width to contents"), true);
            }
            if linked {
                pop_command(
                    menu,
                    LY_RELINK,
                    wide_ptr!("Link to a different view..."),
                    true,
                );
                if !is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"view3d".as_ptr().cast_mut(),
                ) {
                    pop_command(menu, LY_REFIT, wide_ptr!("Fit drawing in box"), true);
                    pop_command(
                        menu,
                        LY_CENTER_VIEW,
                        wide_ptr!("Center drawing in box"),
                        true,
                    );
                }
                if !is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
                    pop_command(menu, LY_REFRESH_ONE, wide_ptr!("Refresh view"), true);
                }
            }
            pop_command(menu, 0, null_mut::<u16>(), false);
        }
        pop_command(menu, LY_CUT, wide_ptr!("Cut\tCtrl+X"), n > 0);
        pop_command(menu, LY_COPY_ITEMS, wide_ptr!("Copy\tCtrl+C"), n > 0);
        pop_command(
            menu,
            LY_PASTE,
            wide_ptr!("Paste\tCtrl+V"),
            count(e.clipboard.as_mut_ptr()) > 0,
        );
        pop_command(menu, LY_DUP_ITEMS, wide_ptr!("Duplicate"), n > 0);
        pop_command(menu, LY_REMOVE, wide_ptr!("Remove\tDel"), n > 0);
        pop_command(
            menu,
            LY_ALL,
            wide_ptr!("Select all\tCtrl+A"),
            count(items_of(e)) > 0,
        );
        if n != 0 {
            pop_command(menu, 0, null_mut::<u16>(), false);
            pop_command(menu, LY_FRONT, wide_ptr!("Bring to front"), true);
            pop_command(menu, LY_BACK, wide_ptr!("Send to back"), true);
            if n > 1 {
                let align: *mut c_void = CreatePopupMenu();
                let mut names: [*mut u16; 8] = [
                    wide_ptr!("Left edges"),
                    wide_ptr!("Right edges"),
                    wide_ptr!("Top edges"),
                    wide_ptr!("Bottom edges"),
                    wide_ptr!("Horizontal centers"),
                    wide_ptr!("Vertical centers"),
                    wide_ptr!("Space horizontally"),
                    wide_ptr!("Space vertically"),
                ];
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut u16; 8]>() / size_of::<*mut u16>()) as i32)) {
                        pop_command(align, LY_LEFT_ALIGN + k, names[k as usize], k < 6 || n > 2);
                        k += 1;
                    }
                }
                AppendMenuW(menu, 16u32, align as u64, wide_ptr!("Align and space"));
            }
        }
        pop_command(menu, 0, null_mut::<u16>(), false);
        let views: *mut c_void = CreatePopupMenu();
        let pages: *mut c_void = CreatePopupMenu();
        let drawing: *mut c_void = CreatePopupMenu();
        page_popup(pages, e);
        view_popup(views, e);
        {
            let mut k: i32 = LY_TEXT;
            while k <= LY_REVISIONS {
                pop_command(drawing, k, null_mut::<u16>(), true);
                k += 1;
            }
        }
        AppendMenuW(menu, 16u32, pages as u64, wide_ptr!("Page"));
        AppendMenuW(menu, 16u32, views as u64, wide_ptr!("View"));
        AppendMenuW(menu, 16u32, drawing as u64, wide_ptr!("Draw"));
        pop_command(menu, LY_SCHEDULE, null_mut::<u16>(), true);
        pop_command(menu, LY_IMAGE, null_mut::<u16>(), true);
    }
    if button != 0 {
        let mut r: tagRECT = tagRECT::default();
        GetWindowRect(GetDlgItem(e.owner, button), &raw mut r);
        point0 = tagPOINT {
            x: r.left,
            y: r.bottom,
        };
    }
    let cmd: i32 = native_popup(menu, (256 | 2) as u32, point0.x, point0.y, e.owner);
    DestroyMenu(menu);
    action(e, cmd);
}

/* GDI maps each axis to the rounded paper rectangle. Keep grips and
pointer coordinates on that same rectangle even between paint messages. */

unsafe fn paper_scale(e: &mut SheetEditor) -> V {
    let b: PaperFrame = sheet_frame(e.layout.as_mut_ptr(), page_of(e));
    return v(
        fmax(1.0f64, (e.sheet.right - e.sheet.left) as f64) / b.w,
        fmax(1.0f64, (e.sheet.bottom - e.sheet.top) as f64) / b.h,
    );
}

unsafe fn paper_zoom(e: &mut SheetEditor) -> f64 {
    return paper_scale(e).x;
}

unsafe fn to_paper(e: &mut SheetEditor, p: V) -> V {
    let k: V = paper_scale(e);
    return v(
        (p.x - (e.sheet.left as f64)) / k.x,
        (p.y - (e.sheet.top as f64)) / k.y,
    );
}

unsafe fn sheet_px(e: &mut SheetEditor, p: V) -> tagPOINT {
    let k: V = paper_scale(e);
    return tagPOINT {
        x: clamp(
            round((e.sheet.left as f64) + p.x * k.x),
            -8000000i32 as f64,
            8000000.0f64,
        ) as i32,
        y: clamp(
            round((e.sheet.top as f64) + p.y * k.y),
            -8000000i32 as f64,
            8000000.0f64,
        ) as i32,
    };
}

unsafe fn grip_at(e: &mut SheetEditor, p: V) -> i32 {
    let mut grips: [V; 8] = [V::default(); 8];
    let n: i32 = sheet_grips(
        e.layout.as_mut_ptr(),
        page_of(e),
        primary(e),
        &raw mut grips as *mut V,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            if (dist(p, grips[i as usize]) * paper_zoom(e) <= (ui_px(6) as f64)) {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn overlay(e: &mut SheetEditor, dc: *mut c_void) {
    let saved: i32 = SaveDC(dc);
    if saved == 0 {
        return;
    }
    SetBkMode(dc, 1);
    let c: u32 = GetSysColor(13);
    let pen: *mut c_void = CreatePen(2, 1, c);
    SelectObject(dc, pen);
    SelectObject(dc, GetStockObject(5));
    let s: *mut Json = page_of(e);
    let items: *mut Json = items_of(e);
    {
        let mut i: i32 = 0;
        while i < count(items) {
            if (i < 2048
                && (e.selected[i as usize] as i32) != 0
                && !sheet_hidden(e.layout.as_mut_ptr(), at(items, i)))
            {
                let b: Bounds = sheet_bounds(e.layout.as_mut_ptr(), s, at(items, i));
                let lo: tagPOINT = sheet_px(e, b.lo);
                let hi: tagPOINT = sheet_px(e, b.hi);
                Rectangle(
                    dc,
                    lo.x - ui_px(2),
                    lo.y - ui_px(2),
                    hi.x + ui_px(3),
                    hi.y + ui_px(3),
                );
            }
            i += 1;
        }
    }
    if (e.placing as i32) != 0 && !primary(e).is_null() {
        let o: *mut Json = primary(e);
        let a: tagPOINT = sheet_px(e, e.end);
        let b: tagPOINT = sheet_px(
            e,
            add(
                e.end,
                v(
                    num(o, c"w".as_ptr().cast_mut()),
                    num(o, c"h".as_ptr().cast_mut()),
                ),
            ),
        );
        Rectangle(dc, a.x, a.y, b.x, b.y);
    }
    if e.gesture == SELECT_WINDOW || e.gesture == DRAW_SHAPE || (e.arming as i32) != 0 {
        let a: tagPOINT = sheet_px(e, e.start);
        let b: tagPOINT = sheet_px(e, e.end);
        if ((e.gesture == DRAW_SHAPE || (e.arming as i32) != 0)
            && e.tool >= LY_DIM
            && e.tool <= LY_ARROW)
        {
            MoveToEx(dc, a.x, a.y, null_mut::<tagPOINT>());
            LineTo(dc, b.x, b.y);
        } else if e.gesture == DRAW_SHAPE && e.tool == LY_CIRCLE {
            Ellipse(dc, a.x, a.y, b.x, b.y);
        } else {
            Rectangle(dc, a.x, a.y, b.x, b.y);
        }
    }
    let guide: tagPOINT = sheet_px(e, e.guide);
    if e.guide_x {
        MoveToEx(dc, guide.x, e.sheet.top, null_mut::<tagPOINT>());
        LineTo(dc, guide.x, e.sheet.bottom);
    }
    if e.guide_y {
        MoveToEx(dc, e.sheet.left, guide.y, null_mut::<tagPOINT>());
        LineTo(dc, e.sheet.right, guide.y);
    }
    let mut grips: [V; 8] = [V::default(); 8];
    let n: i32 = sheet_grips(
        e.layout.as_mut_ptr(),
        s,
        primary(e),
        &raw mut grips as *mut V,
    );
    SelectObject(dc, GetStockObject(6));
    SelectObject(dc, GetSysColorBrush(13));
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let p: tagPOINT = sheet_px(e, grips[i as usize]);
                if i == 6
                    && (is(
                        primary(e),
                        c"kind".as_ptr().cast_mut(),
                        c"schedule".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    let mut diamond: [tagPOINT; 4] = [
                        tagPOINT {
                            x: p.x - ui_px(6),
                            y: p.y,
                        },
                        tagPOINT {
                            x: p.x,
                            y: p.y - ui_px(6),
                        },
                        tagPOINT {
                            x: p.x + ui_px(6),
                            y: p.y,
                        },
                        tagPOINT {
                            x: p.x,
                            y: p.y + ui_px(6),
                        },
                    ];
                    Polygon(dc, &raw mut diamond as *mut tagPOINT, 4);
                } else {
                    Rectangle(
                        dc,
                        p.x - ui_px(4),
                        p.y - ui_px(4),
                        p.x + ui_px(5),
                        p.y + ui_px(5),
                    );
                }
            }
            i += 1;
        }
    }
    RestoreDC(dc, saved);
    DeleteObject(pen);
}

unsafe fn paint_sheet(e: &mut SheetEditor, target: *mut c_void, mut r: tagRECT) {
    let buffer: *mut c_void = CreateCompatibleDC(target);
    let bitmap: *mut c_void = if !buffer.is_null() {
        CreateCompatibleBitmap(target, r.right, r.bottom)
    } else {
        null_mut::<c_void>()
    };
    let old: *mut c_void = if !bitmap.is_null() {
        SelectObject(buffer, bitmap)
    } else {
        null_mut::<c_void>()
    };
    let dc: *mut c_void = if !old.is_null() { buffer } else { target };
    FillRect(dc, &raw mut r, GetSysColorBrush(12));
    let s: *mut Json = page_of(e);
    e.sheet = fit_rect(r, sheet_frame(e.layout.as_mut_ptr(), s), e.zoom, e.offset);
    let ok: bool = draw_layout_page(dc, e.layout.as_mut_ptr(), s, e.sheet);
    overlay(e, dc);
    if !old.is_null() {
        BitBlt(target, 0, 0, r.right, r.bottom, buffer, 0, 0, 13369376u32);
        SelectObject(buffer, old);
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    if !buffer.is_null() {
        DeleteDC(buffer);
    }
    sheet_status(e, ok);
}

fn held(key: i32) -> bool {
    return ((GetKeyState(key) as i32) & 32768) != 0;
}

fn constrain(a: V, b: V, square: bool) -> V {
    let d: V = sub(b, a);
    if square {
        let s: f64 = fmax(fabs(d.x), fabs(d.y));
        return add(a, v(copysign(s, d.x), copysign(s, d.y)));
    }
    let theta: f64 =
        (round((atan2(d.y, d.x) * 4.0f64) / 3.141592653589793f64) * 3.141592653589793f64) / 4.0f64;
    return add(a, mul(v(cos(theta), sin(theta)), dist(a, b)));
}

unsafe fn guide_point(e: &mut SheetEditor, p: V, move_: *mut Bounds) -> V {
    e.guide_x = false;
    e.guide_y = false;
    if !e.snap || (held(18) as i32) != 0 {
        return p;
    }
    let mut out: V = sheet_point(p, true);
    let mut near0: V = v(
        (ui_px(5) as f64) / paper_zoom(e),
        (ui_px(5) as f64) / paper_zoom(e),
    );
    let mut from: [V; 3] = {
        let mut values = [V::default(); 3];
        values[0] = p;
        values
    };
    if !move_.is_null() {
        from[0] = (*move_).lo;
        from[1] = mul(add((*move_).lo, (*move_).hi), 0.5f64);
        from[2] = (*move_).hi;
    }
    let s: *mut Json = page_of(e);
    let items: *mut Json = items_of(e);
    let b: PaperFrame = sheet_frame(e.layout.as_mut_ptr(), s);
    {
        let mut i: i32 = -1i32;
        'cycle1: while i < count(items) {
            {
                let mut bounds0: Bounds = Bounds::default();
                if i < 0 {
                    bounds0 = Bounds {
                        lo: v(b.m + b.pad, b.m + b.pad),
                        hi: v(b.w - b.right - b.m - b.pad, b.h - b.bottom - b.m - b.pad),
                        valid: true,
                    };
                } else {
                    if i >= 2048
                        || (e.selected[i as usize] as i32) != 0
                        || (sheet_hidden(e.layout.as_mut_ptr(), at(items, i)) as i32) != 0
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    bounds0 = sheet_bounds(e.layout.as_mut_ptr(), s, at(items, i));
                }
                let mut to: [V; 3] = [
                    bounds0.lo,
                    mul(add(bounds0.lo, bounds0.hi), 0.5f64),
                    bounds0.hi,
                ];
                {
                    let mut k: i32 = 0;
                    while k < (if !move_.is_null() { 3 } else { 1 }) {
                        {
                            let mut j: i32 = 0;
                            while j < 3 {
                                {
                                    let d: V = sub(to[j as usize], from[k as usize]);
                                    if fabs(d.x) < near0.x {
                                        near0.x = fabs(d.x);
                                        out.x = p.x + d.x;
                                        e.guide.x = to[j as usize].x;
                                        e.guide_x = true;
                                    }
                                    if fabs(d.y) < near0.y {
                                        near0.y = fabs(d.y);
                                        out.y = p.y + d.y;
                                        e.guide.y = to[j as usize].y;
                                        e.guide_y = true;
                                    }
                                }
                                j += 1;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return out;
}

fn move_items(e: &mut SheetEditor, delta: V) {
    let count = e.items().count().min(e.selected.len() as i32);
    for i in 0..count {
        if e.selected[i as usize] {
            let start = e
                .original
                .as_ref()
                .map_or_else(|| e.items(), json::Owned::view)
                .at(i)
                .xy();
            e.items_edit().at(i).set_xy(add(start, delta));
        }
    }
}

unsafe fn drag_update(e: &mut SheetEditor, px: V) {
    let shift: bool = held(16);
    let p: V = to_paper(e, px);
    if e.gesture == PAN_PAGE {
        e.offset = add(e.start, sub(px, e.drag_start));
    } else if (e.placing as i32) != 0 && !primary(e).is_null() {
        e.end = sheet_placement(
            e.layout.as_mut_ptr(),
            page_of(e),
            primary(e),
            p,
            (e.snap as i32) != 0 && !held(18),
        );
    } else if e.gesture == DRAW_SHAPE || (e.arming as i32) != 0 {
        e.end = guide_point(e, p, null_mut::<Bounds>());
        if ((shift as i32) != 0
            && ((e.tool >= LY_DIM && e.tool <= LY_ARROW) || e.tool == LY_CIRCLE))
        {
            e.end = constrain(e.start, e.end, e.tool == LY_CIRCLE);
        }
    } else if e.gesture == SELECT_WINDOW {
        e.end = p;
    } else if e.gesture != IDLE {
        let o: *mut Json = primary(e);
        let orig: *mut Json = at(
            e.original
                .as_mut()
                .map_or(null_mut(), json::Owned::as_mut_ptr),
            e.item,
        );
        if (o.is_null() || orig.is_null() || dist(px, e.drag_start) < (ui_px(2) as f64)) {
            return;
        }
        let mut d: V = sub(p, e.start);
        if e.gesture == PAN_VIEWPORT {
            d = mul(d, scales[scale_index(orig) as usize].divisor);
            setnum(
                o,
                c"cx".as_ptr().cast_mut(),
                num(orig, c"cx".as_ptr().cast_mut()) - d.x,
            );
            setnum(
                o,
                c"cy".as_ptr().cast_mut(),
                num(orig, c"cy".as_ptr().cast_mut())
                    + (if (is(
                        orig,
                        c"kind".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        d.y
                    } else {
                        (-d.y)
                    }),
            );
        } else if e.gesture == MOVE_ITEMS {
            let lock_x: bool = ((shift as i32) != 0 && fabs(d.x) < fabs(d.y));
            let lock_y: bool = (shift as i32) != 0 && !lock_x;
            if lock_x {
                d.x = 0.0f64;
            }
            if lock_y {
                d.y = 0.0f64;
            }
            let mut b: Bounds = sheet_bounds(e.layout.as_mut_ptr(), page_of(e), orig);
            b.lo = add(b.lo, d);
            b.hi = add(b.hi, d);
            d = sub(guide_point(e, add(xy(orig), d), &raw mut b), xy(orig));
            if lock_x {
                d.x = 0.0f64;
                e.guide_x = false;
            }
            if lock_y {
                d.y = 0.0f64;
                e.guide_y = false;
            }
            move_items(e, d);
        } else if e.gesture == RESIZE_ITEM {
            let mut to: V = guide_point(e, p, null_mut::<Bounds>());
            if ((two_point_item(orig) as i32) != 0 && e.handle < 2 && (shift as i32) != 0) {
                let mut origin: V = xy(orig);
                if e.handle == 0 {
                    origin = add(
                        origin,
                        v(
                            num(orig, c"w".as_ptr().cast_mut()),
                            num(orig, c"h".as_ptr().cast_mut()),
                        ),
                    );
                }
                to = constrain(origin, to, false);
            }
            resize_sheet_item(
                o,
                orig,
                e.handle,
                to,
                ((shift as i32) != 0
                    && ((is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"circle".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"view3d".as_ptr().cast_mut(),
                        ) as i32)
                            != 0))
                    || (is(o, c"kind".as_ptr().cast_mut(), c"image".as_ptr().cast_mut()) as i32)
                        != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"callout".as_ptr().cast_mut(),
                    ) as i32)
                        != 0,
            );
        }
    } else {
        return;
    }
    InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
}

unsafe fn clear_drag(e: &mut SheetEditor, revert: bool) {
    if (revert as i32) != 0 && e.gesture == PAN_PAGE {
        e.offset = e.start;
    }
    e.cancel_items(revert);
    e.guide_x = false;
    e.guide_y = false;
    e.gesture = IDLE;
    if revert {
        e.arming = false;
    }
    if GetCapture() == e.canvas {
        ReleaseCapture();
    }
    InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
}

unsafe fn drag_start(e: &mut SheetEditor, px: V, middle: bool) {
    if e.gesture != IDLE {
        return;
    }
    if !e.closed.get() {
        SetFocus(e.canvas);
    }
    e.drag_start = px;
    let s: *mut Json = page_of(e);
    let items: *mut Json = items_of(e);
    let p: V = to_paper(e, px);
    if (middle as i32) != 0 || (e.space as i32) != 0 {
        e.arming = false;
        e.gesture = PAN_PAGE;
        e.start = e.offset;
    } else if (e.placing as i32) != 0 && !primary(e).is_null() {
        setxy(
            primary(e),
            sheet_placement(
                e.layout.as_mut_ptr(),
                s,
                primary(e),
                p,
                (e.snap as i32) != 0 && !held(18),
            ),
        );
        e.placing = false;
        remember_sheet(e);
        reload_sheet(e);
        return;
    } else if e.tool != LY_SELECT {
        if !e.arming {
            e.start = guide_point(e, p, null_mut::<Bounds>());
        }
        e.end = guide_point(e, p, null_mut::<Bounds>());
        e.gesture = DRAW_SHAPE;
    } else {
        e.start = {
            let value = p;
            e.end = value;
            value
        };
        let hit: i32 = sheet_hit(
            e.layout.as_mut_ptr(),
            s,
            p,
            (ui_px(5) as f64) / paper_zoom(e),
        );
        if hit >= 2048 {
            return;
        }
        e.handle = grip_at(e, p);
        if e.handle >= 0 {
            e.gesture = RESIZE_ITEM;
        } else if hit >= 0 {
            if held(17) {
                e.selected[hit as usize] = !e.selected[hit as usize];
                if e.selected[hit as usize] {
                    e.item = hit;
                }
                refresh_primary(e);
                reload_sheet(e);
                return;
            }
            if !e.selected[hit as usize] {
                choose_one(e, hit);
            }
            e.item = hit;
            let pan: bool = (held(18) as i32) != 0
                && ((is(
                    primary(e),
                    c"kind".as_ptr().cast_mut(),
                    c"plan".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        primary(e),
                        c"kind".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0);
            e.gesture = if (pan as i32) != 0 {
                PAN_VIEWPORT
            } else {
                MOVE_ITEMS
            };
        } else {
            if !held(17) {
                choose_one(e, -1i32);
            }
            e.gesture = SELECT_WINDOW;
        }
        if e.gesture != SELECT_WINDOW {
            e.original = e.items().duplicate();
        }
        reload_sheet(e);
    }
    if !e.closed.get() {
        SetCapture(e.canvas);
    }
}

unsafe fn finish_drag(e: &mut SheetEditor, px: V) {
    if e.gesture == IDLE {
        return;
    }
    let gesture: i32 = e.gesture;
    drag_update(e, px);
    clear_drag(
        e,
        (e.original.is_some() && dist(px, e.drag_start) < (ui_px(2) as f64)),
    );
    if gesture == PAN_PAGE {
        return;
    }
    let s: *mut Json = page_of(e);
    let items: *mut Json = items_of(e);
    if gesture == DRAW_SHAPE {
        if (!e.arming
            && e.tool >= LY_DIM
            && e.tool <= LY_CLOUD
            && dist(px, e.drag_start) < (ui_px(3) as f64))
        {
            e.arming = true;
            return;
        }
        e.arming = false;
        let o: *mut Json = draw_sheet_item(e.layout.as_mut_ptr(), s, e.tool, e.start, e.end);
        if o.is_null() {
            warning(e.owner, wide_ptr!("A page can hold up to 2,048 items."));
            return;
        }
        choose_one(e, count(items) - 1);
        if e.tool == LY_TEXT && !edit_note_text(e.owner, o, false) {
            remove_at(items, e.item);
            choose_one(e, -1i32);
        } else if e.tool == LY_CALLOUT {
            edit_item(e, LY_EDIT);
        }
        e.tool = LY_SELECT;
    } else if gesture == SELECT_WINDOW && dist(px, e.drag_start) > (ui_px(2) as f64) {
        let mut window: Bounds = Bounds::default();
        include(&raw mut window, e.start);
        include(&raw mut window, e.end);
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(items) {
                {
                    let o: *mut Json = at(items, i);
                    if i >= 2048 || (sheet_hidden(e.layout.as_mut_ptr(), o) as i32) != 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let b: Bounds = sheet_bounds(e.layout.as_mut_ptr(), s, o);
                    let crossing: bool = e.start.x > e.end.x;
                    if ((if (crossing as i32) != 0 {
                        ((b.hi.x >= window.lo.x
                            && b.lo.x <= window.hi.x
                            && b.hi.y >= window.lo.y
                            && b.lo.y <= window.hi.y) as i32)
                    } else {
                        ((b.lo.x >= window.lo.x
                            && b.hi.x <= window.hi.x
                            && b.lo.y >= window.lo.y
                            && b.hi.y <= window.hi.y) as i32)
                    }) != 0)
                    {
                        e.selected[i as usize] = true;
                    }
                }
                i += 1;
            }
        }
        refresh_primary(e);
    }
    remember_sheet(e);
    reload_sheet(e);
}

unsafe fn sheet_key(e: &mut SheetEditor, key: i32, repeat: bool) -> bool {
    let ctrl: bool = held(17);
    let shift: bool = held(16);
    let alt: bool = held(18);
    if key == 27 {
        if e.gesture != IDLE || (e.arming as i32) != 0 {
            clear_drag(e, true);
        } else if e.placing {
            e.placing = false;
            InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
        } else if e.tool != LY_SELECT || selected_count0(e) != 0 {
            action(e, LY_SELECT);
        }
        return true;
    }
    if e.gesture != IDLE {
        return ((gesture_key(key, ctrl, alt) as i32) != 0 || (key >= 37 && key <= 40));
    }
    if key == 32 && !ctrl && !alt {
        if e.tool != LY_SELECT {
            action(e, LY_SELECT);
        }
        e.space = true;
        return true;
    }
    if !ctrl && !alt && key >= 37 && key <= 40 {
        let step: f64 = if (shift as i32) != 0 {
            0.5f64
        } else {
            0.0625f64
        };
        move_items(
            e,
            v(
                if key == 37 {
                    (-step)
                } else {
                    (if key == 39 { step } else { 0.0f64 })
                },
                if key == 38 {
                    (-step)
                } else {
                    (if key == 40 { step } else { 0.0f64 })
                },
            ),
        );
        remember_sheet(e);
        reload_sheet(e);
        return true;
    }
    let mut cmd: i32 = 0;
    if !ctrl && !alt {
        'cases1: {
            match key {
                8 => {
                    cmd = LY_REMOVE;
                }
                13 => {
                    cmd = LY_EDIT;
                }
                34 => {
                    cmd = LY_NEXT;
                }
                33 => {
                    cmd = LY_PREV;
                }
                187 | 107 => {
                    cmd = LY_ZOOM_IN;
                }
                189 | 109 => {
                    cmd = LY_ZOOM_OUT;
                }
                36 => {
                    cmd = LY_FIT;
                }
                _ => {}
            }
        }
    }
    if cmd != 0 && (!repeat || (hotkey_repeat(cmd) as i32) != 0) {
        action(e, cmd);
    }
    return cmd != 0;
}

/// # Safety
/// Windows supplies the live subclass chain. No Rust address is stored
/// on the child. Resolve its parent and verify the canvas for each event.
unsafe extern "C" fn canvas_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    uid: u64,
    _arg: u64,
) -> i64 {
    if msg == 130 {
        unsafe { RemoveWindowSubclass(h, canvas_proc, uid) };
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    }
    let Some(host) = workspace_state::<SheetHost>(unsafe { GetParent(h) }) else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    if msg == 20 {
        return 1;
    }
    if msg == 135 {
        return if wp == 9 { 256 } else { 1 | 128 | 4 };
    }
    // Ordinary painting must reach the owner-draw handler with no edit held.
    if !matches!(
        msg,
        8 | 31 | 32 | 123 | 256 | 257 | 258 | 260 | 512..=515 | 519 | 520 | 522 | 533
    ) {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    }
    let result = unsafe {
        host.update(|editor| {
            if editor.canvas != h {
                return DefSubclassProc(h, msg, wp, lp);
            }
            sheet_input(editor, h, msg, wp, lp)
        })
    };
    if let Some(result) = result {
        return result;
    }
    if host.closed.get() {
        return 0;
    }
    if matches!(msg, 533 | 31) {
        host.cancel.set(true);
        return 0;
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// # Safety
/// Only the canvas's registered subclass may dispatch these messages.
unsafe fn sheet_input(e: &mut SheetEditor, h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let px: V = v(
        (((((lp as u64) & 65535u64) as u16) as i16) as i32) as f64,
        ((((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
    );
    if (msg >= 512u32 && msg <= 526u32) || msg == 123u32 || msg == 32u32 {
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(h, &raw mut r);
        e.sheet = fit_rect(
            r,
            sheet_frame(e.layout.as_mut_ptr(), page_of(e)),
            e.zoom,
            e.offset,
        );
    }
    'cases1: {
        match msg {
            256 | 260 => {
                if (!alt_graph()
                    && (sheet_key(e, wp as i32, ((lp & ((1 << 30) as i64)) != 0i64)) as i32) != 0)
                {
                    return 0i64;
                }
            }
            8 => {
                e.space = false;
            }
            257 => {
                if wp == 32u64 {
                    e.space = false;
                }
            }
            258 => {
                return 0i64;
            }
            513 | 519 => {
                drag_start(e, px, msg == 519u32);
                return 0i64;
            }
            512 => {
                drag_update(e, px);
                return 0i64;
            }
            514 | 520 => {
                finish_drag(e, px);
                return 0i64;
            }
            515 => {
                if e.arming {
                    drag_start(e, px, false);
                    finish_drag(e, px);
                } else if !primary(e).is_null() {
                    action(e, LY_EDIT);
                }
                return 0i64;
            }
            533 | 31 => {
                if e.gesture != IDLE {
                    clear_drag(e, true);
                }
                return 0i64;
            }
            522 => {
                let mut pt: tagPOINT = tagPOINT {
                    x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                    y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
                };
                ScreenToClient(h, &raw mut pt);
                if e.gesture == IDLE {
                    zoom_at(
                        e,
                        pow(
                            1.2f64,
                            ((((((wp >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
                        ),
                        v(pt.x as f64, pt.y as f64),
                    );
                }
                return 0i64;
            }
            123 => {
                if e.placing {
                    e.placing = false;
                    InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
                    return 0i64;
                }
                if e.gesture != IDLE || (e.arming as i32) != 0 {
                    clear_drag(e, true);
                    return 0i64;
                }
                let mut pt: tagPOINT = tagPOINT {
                    x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                    y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
                };
                if pt.x == (-1i32) && pt.y == (-1i32) {
                    GetCursorPos(&raw mut pt);
                } else {
                    let mut local: tagPOINT = pt;
                    ScreenToClient(h, &raw mut local);
                    let hit: i32 = sheet_hit(
                        e.layout.as_mut_ptr(),
                        page_of(e),
                        to_paper(e, v(local.x as f64, local.y as f64)),
                        (ui_px(5) as f64) / paper_zoom(e),
                    );
                    if (hit < 0 || hit >= 2048 || !e.selected[hit as usize]) {
                        choose_one(e, hit);
                    } else {
                        e.item = hit;
                    }
                    reload_sheet(e);
                }
                SetFocus(h);
                popup(e, 0, pt);
                return 0i64;
            }
            32 => {
                if ((((lp as u64) & 65535u64) as u16) as i32) == 1 {
                    let mut shape = SystemCursor::Arrow;
                    let mut pt: tagPOINT = tagPOINT::default();
                    GetCursorPos(&raw mut pt);
                    ScreenToClient(h, &raw mut pt);
                    let pos: V = to_paper(e, v(pt.x as f64, pt.y as f64));
                    if (e.space as i32) != 0 || e.gesture == PAN_PAGE || e.gesture == PAN_VIEWPORT {
                        shape = SystemCursor::Hand;
                    } else if e.tool != LY_SELECT || (e.placing as i32) != 0 {
                        shape = SystemCursor::Cross;
                    } else {
                        let handle: i32 = grip_at(e, pos);
                        if handle >= 0 {
                            const GRIPS: [SystemCursor; 8] = [
                                SystemCursor::NorthWest,
                                SystemCursor::NorthEast,
                                SystemCursor::NorthWest,
                                SystemCursor::NorthEast,
                                SystemCursor::Vertical,
                                SystemCursor::Horizontal,
                                SystemCursor::Vertical,
                                SystemCursor::Horizontal,
                            ];
                            shape = if (two_point_item(primary(e)) as i32) != 0 {
                                SystemCursor::Cross
                            } else {
                                GRIPS
                                    .get(handle as usize)
                                    .copied()
                                    .unwrap_or(SystemCursor::Arrow)
                            };
                        } else if sheet_hit(
                            e.layout.as_mut_ptr(),
                            page_of(e),
                            pos,
                            (ui_px(5) as f64) / paper_zoom(e),
                        ) >= 0
                        {
                            shape = if (held(18) as i32) != 0 {
                                SystemCursor::Hand
                            } else {
                                SystemCursor::Move
                            };
                        }
                    }
                    shape.show();
                    return 1i64;
                }
            }
            _ => {}
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn measure_controls(e: &mut SheetEditor) {
    static anchors: [DialogAnchor; 9] = [
        DialogAnchor {
            id: 25,
            flags: GROW_X | GROW_Y,
        },
        DialogAnchor {
            id: 26,
            flags: GROW_X | MOVE_Y,
        },
        DialogAnchor {
            id: 39,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 40,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 41,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 42,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 43,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 44,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 1,
            flags: MOVE_X | MOVE_Y,
        },
    ];
    e.frame = dialog_layout(e.owner, &anchors);
}

/// # Safety
/// Only the registered dialog may dispatch this message and lend its payload.
unsafe fn sheet_dialog(
    e: &mut SheetEditor,
    window: DialogWindow<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    if msg == 272 {
        e.owner = h;
        e.canvas = GetDlgItem(h, 25);
        if e.canvas.is_null() || SetWindowSubclass(e.canvas, canvas_proc, 1, 0) == 0 {
            DestroyWindow(h);
            return 0;
        }
        e.drawing = DrawingMark::capture();
        e.document_stamp = PlanRef::from_raw(plan()).field(c"layout").stamp(0);
        e.draft_stamp = e.layout.view().stamp(0);
        measure_controls(e);
        ((SendMessageW(GetDlgItem(h, 35), 323u32, 0u64, wide_ptr!("Select") as i64) as u32) as i32);
        {
            let mut cmd: i32 = LY_TEXT;
            while cmd <= LY_REVISIONS {
                {
                    let mut name: [u16; 256] = [0; 256];
                    wide_source(&mut name, action_name(cmd));
                    ((SendMessageW(
                        GetDlgItem(h, 35),
                        323u32,
                        0u64,
                        (&raw mut name as *mut u16) as i64,
                    ) as u32) as i32);
                }
                cmd += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[DrawingScale; 13]>() / size_of::<DrawingScale>()) as i32)) {
                {
                    let mut label: [i8; 128] = [0; 128];
                    let mut name: [u16; 128] = [0; 128];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%s%s".as_ptr().cast_mut(),
                        scales[i as usize].name.as_ptr(),
                        if i < 9 {
                            c" in per ft".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                    write_wide(&mut name, fixed_cstr(&label));
                    ((SendMessageW(
                        GetDlgItem(h, 24),
                        323u32,
                        0u64,
                        (&raw mut name as *mut u16) as i64,
                    ) as u32) as i32);
                }
                i += 1;
            }
        }
        if !window.is_live() {
            return 0;
        }
        if count(get(e.layout.as_mut_ptr(), c"sheets".as_ptr().cast_mut())) == 0
            && e.initial != LY_DEFAULTS
            && e.initial != LY_MASTER
            && e.initial != LY_AFTER
            && e.initial != LY_BEFORE
            && e.initial != LY_NEW
            && e.initial != LY_SEND
            && e.initial != LY_TITLE
            && e.initial != LY_PAGE_INFO
            && e.initial != LY_CHANGE
            && e.initial != LY_DISPLAY
        {
            new_sheet(e.layout.as_mut_ptr(), false);
            switch_sheet(e, 0);
            remember_sheet(e);
        }
        reload_sheet(e);
        if !window.is_live() {
            return 0;
        }
        if !e.closed.get() {
            SetFocus(e.canvas);
        }
        if !window.is_live() {
            return 0;
        }
        PostMessageW(h, (32768 + 42) as u32, 0u64, 0i64);
        return 0i64;
    }
    if msg == ((32768 + 50) as u32) {
        if e.gesture == IDLE {
            sync_sheet(e, false);
            reload_sheet(e);
        }
        return 1i64;
    }
    if msg == ((32768 + 53) as u32) {
        let repeat: bool = ((lp & ((1 << 30) as i64)) != 0i64);
        if (wp == 27u64 && (repeat as i32) != 0) || (sheet_key(e, wp as i32, repeat) as i32) != 0 {
            window.reply(1);
            return 1i64;
        }
        return 0i64;
    }
    if msg == ((32768 + 51) as u32) {
        let mut cmd: i32 = wp as i32;
        if cmd == SHEETS {
            cmd = 0;
        } else if cmd < LY_SEND || cmd > LY_NEXT || cmd == LY_OUTLINE || cmd == LY_PLAN_PDF {
            'cases3: {
                match cmd {
                    SELECT_TOOL => {
                        cmd = LY_SELECT;
                    }
                    PRINT_PLAN | PDF_FILE => {}
                    UNDO => {
                        cmd = LY_UNDO;
                    }
                    REDO => {
                        cmd = LY_REDO;
                    }
                    CUT => {
                        cmd = LY_CUT;
                    }
                    COPY_ITEM => {
                        cmd = LY_COPY_ITEMS;
                    }
                    DUPLICATE_ITEM => {
                        cmd = LY_DUP_ITEMS;
                    }
                    PASTE_HOLD => {}
                    PASTE => {
                        cmd = LY_PASTE;
                    }
                    SPEC => {
                        cmd = LY_PROPERTIES;
                    }
                    DELETE_ITEM => {
                        cmd = LY_REMOVE;
                    }
                    SELECT_ALL => {
                        cmd = LY_ALL;
                    }
                    ZOOM_IN => {
                        cmd = LY_ZOOM_IN;
                    }
                    ZOOM_OUT => {
                        cmd = LY_ZOOM_OUT;
                    }
                    FIT => {
                        cmd = LY_FIT;
                    }
                    _ => {
                        return 0i64;
                    }
                }
            }
        }
        sync_sheet(e, false);
        action(e, cmd);
        window.reply(1);
        return 1i64;
    }
    if msg == ((32768 + 42) as u32) {
        if e.initial != SHEETS {
            action(e, e.initial);
        }
        return 1i64;
    }
    if resize_dialog(h, e.frame, msg, wp, lp) {
        if msg == 5u32 {
            InvalidateRect(e.canvas, null_mut::<tagRECT>(), 0);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 25u64 {
        let Some(di) = window.draw_item(wp, lp) else {
            return 0;
        };
        paint_sheet(e, di.hDC, di.rcItem);
        return 1i64;
    }
    if msg == 16u32 {
        PostMessageW(app().main.get(), (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let control: i32 = ((wp & 65535u64) as u16) as i32;
    let notify: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    let mut cmd: i32 = 0;
    if control == 2 {
        return sheet_key(e, 27, false) as i64;
    }
    if control == 1 {
        if e.gesture != IDLE || (e.arming as i32) != 0 {
            clear_drag(e, true);
            return 1i64;
        }
        PostMessageW(app().main.get(), (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    if control == 10 || control == 11 {
        if notify == 2 {
            action(
                e,
                if control == 10 {
                    LY_SHEET_SETUP
                } else {
                    LY_EDIT
                },
            );
            return 1i64;
        }
        if notify != 1 {
            return 0i64;
        }
        if control == 10 {
            switch_sheet(
                e,
                ((SendMessageW(GetDlgItem(h, 10), 392u32, 0u64, 0i64) as u32) as i32) - 1,
            );
        } else {
            let list: *mut c_void = GetDlgItem(h, 11);
            choose_one(e, -1i32);
            {
                let mut i: i32 = 0;
                while i < count(items_of(e)) {
                    if i < 2048 {
                        e.selected[i as usize] =
                            ((SendMessageW(list, 391u32, i as u64, 0i64) as u32) as i32) > 0;
                    }
                    i += 1;
                }
            }
            e.item = (SendMessageW(list, 415u32, 0u64, 0i64) as u32) as i32;
            refresh_primary(e);
            e.tool = LY_SELECT;
            e.arming = false;
        }
        reload_sheet(e);
        return 1i64;
    }
    if control == 24 || control == 35 {
        if notify != 1 {
            return 0i64;
        }
        let i: i32 = (SendMessageW(GetDlgItem(h, control), 327u32, 0u64, 0i64) as u32) as i32;
        if i < 0 {
            return 1i64;
        }
        if (control == 24
            && i < ((size_of::<[DrawingScale; 13]>() / size_of::<DrawingScale>()) as i32)
            && !primary(e).is_null())
        {
            setstr(
                primary(e),
                c"scale".as_ptr().cast_mut(),
                scales[i as usize].name.as_ptr(),
            );
            remember_sheet(e);
            reload_sheet(e);
        } else if control == 35 {
            action(
                e,
                if i != 0 {
                    ((LY_TEXT + i) - 1)
                } else {
                    LY_SELECT
                },
            );
        }
        if !e.closed.get() {
            SetFocus(e.canvas);
        }
        return 1i64;
    }
    if notify != 0 {
        return 0i64;
    }
    if control == 12 || control == 32 {
        popup(e, control, tagPOINT::default());
    } else if control == 38 {
        e.snap = IsDlgButtonChecked(h, 38) == 1u32;
    } else {
        const left: &[i32; 9] = &[
            LY_AFTER,
            LY_COPY,
            LY_DELETE,
            LY_UP,
            LY_DOWN,
            LY_SHEET_SETUP,
            LY_EDIT,
            LY_REFIT,
            LY_REMOVE,
        ];
        const bottom: &[i32; 18] = &[
            LY_TITLE,
            LY_PAGE_SETUP,
            LY_DISPLAY,
            LY_REVISIONS_EDIT,
            LY_DEFAULTS,
            0,
            LY_SCHEDULE,
            LY_IMAGE,
            0,
            LY_UNDO,
            LY_REDO,
            0,
            LY_PREVIEW,
            LY_PRINT,
            LY_PDF,
            LY_ZOOM_IN,
            LY_ZOOM_OUT,
            LY_FIT,
        ];
        if control >= 13 && control <= 21 {
            cmd = left[(control - 13) as usize];
        }
        if control >= 27 && control <= 44 {
            cmd = bottom[(control - 27) as usize];
        }
        if cmd == 0 {
            return 0i64;
        }
        action(e, cmd);
    }
    if !e.closed.get() {
        SetFocus(e.canvas);
    }
    return 1i64;
}

/// # Safety
/// The editor owns the live main and workspace windows and the scene
/// library for this command.
#[no_mangle]
pub unsafe extern "C" fn open_sheets(cmd: i32) {
    if !on_editor_thread() {
        return;
    }
    let owner = app().main.get();
    if matches!(cmd, LY_SEND | LY_PLAN | LY_3D | LY_ELEVATION) {
        unsafe { send_layout_view(owner, cmd, None) }
        return;
    }
    let pdf = matches!(cmd, LY_SHEET_PDF | PDF_FILE);
    if !workspace_find(SHEETS).is_null() && !pdf {
        unsafe {
            if workspace_show(SHEETS) {
                workspace_command(cmd);
            }
        }
        return;
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let Some(mut layout) = draft_layout(library, drawing) else {
        unsafe {
            warning(
                owner,
                wide_ptr!("This project's layout data is incomplete."),
            )
        }
        return;
    };
    let sheets = layout.view().field(c"sheets");
    let page = current_sheet(sheets);
    if !page_available(cmd, page, sheets.count()) {
        return;
    }
    if pdf {
        unsafe {
            sheet_output(owner, layout.as_mut_ptr(), page, true, cmd == LY_SHEET_PDF);
        }
        return;
    }
    if sheets.count() > 128 || layout.view().field(c"master").count() > 2048 {
        unsafe {
            warning(
                owner,
                wide_ptr!("Layouts support up to 128 pages and 2,048 items per page."),
            )
        }
        return;
    }
    if sheets.children().any(|s| s.field(c"items").count() > 2048) {
        unsafe {
            warning(
                owner,
                wide_ptr!("One of the pages exceeds the limit of 2,048 items."),
            )
        }
        return;
    }
    let session = std::rc::Rc::new(SheetHost::new(SheetEditor::new(layout, cmd, page)));
    // SAFETY: the session owns the draft through the last message.
    if !unsafe { open_workspace(SHEETS, 202, session, SheetHost::message) } {
        unsafe {
            warning(
                owner,
                wide_ptr!("Could not open the layout tab. Close an unused view and try again."),
            )
        }
    }
}

/// # Safety
/// The editor holds its detached layout and the current document is live.
unsafe fn visit_sheet(
    e: &mut SheetEditor,
    key: &std::ffi::CStr,
    placing: Option<(bool, i32)>,
) -> bool {
    if e.closed.get() || e.gesture != IDLE {
        return false;
    }
    unsafe { sync_sheet(e, false) }
    if !e.current() {
        return false;
    }
    let page = if key.is_empty() {
        -1
    } else {
        let Some(index) = e.layout.view().field(c"sheets").id_index(key) else {
            return false;
        };
        index
    };
    switch_sheet(e, page);
    if let Some((all, cmd)) = placing {
        choose_one(e, e.items().count() - 1);
        if all && e.item >= 0 {
            let end = e.item as usize;
            e.selected[end.saturating_sub(3)..=end].fill(true)
        }
        e.placing = !all && cmd != LY_3D && !e.item_view().is_null();
        e.end = e.item_view().xy();
    }
    unsafe { reload_sheet(e) }
    if placing.is_some() && !e.closed.get() {
        unsafe { SetFocus(e.canvas) };
    }
    !e.closed.get()
}

/// # Safety
/// Run on the editor thread. A view sent from this tab already holds
/// the edit. A command from another tab must acquire it after opening.
unsafe fn present_sheet(
    key: &std::ffi::CStr,
    editing: Option<&mut SheetEditor>,
    placing: Option<(bool, i32)>,
) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    if !key.is_empty()
        && unsafe { PlanRef::from_raw(plan()) }
            .property(c"layout.sheets")
            .find_id(key)
            .is_null()
    {
        return false;
    }
    if let Some(editor) = editing {
        return unsafe { visit_sheet(editor, key, placing) };
    }
    if !unsafe { workspace_show(SHEETS) } {
        unsafe { sheet_editor() }
    }
    if !mark.on_floor(app().level.get()).current() {
        return false;
    }
    let Some(host) = workspace_state::<SheetHost>(workspace_find(SHEETS)) else {
        return false;
    };
    unsafe { host.update(|e| visit_sheet(e, key, placing)) }.unwrap_or(false)
}

/// # Safety
/// The page ID is a terminated string. It can be part of the plan and
/// must be copied before opening a window or processing other messages.
#[no_mangle]
pub unsafe extern "C" fn show_layout_page(page_id: *mut i8) -> bool {
    if page_id.is_null() || !on_editor_thread() {
        return false;
    }
    let key = unsafe { std::ffi::CStr::from_ptr(page_id) }.to_owned();
    unsafe { present_sheet(&key, None, None) }
}

#[test]
fn sheet_session_excludes_nested_edits_and_owns_cancelled_drags() {
    let layout = json::Owned::from_bytes(
        br#"{"sheets":[{"id":"x","items":[{"id":"a"},{"id":"b"}]}],"master":[{"id":"top"}]}"#,
    )
    .unwrap();
    let saved = ACTIVE_SHEET.get();
    let host = SheetHost::new(SheetEditor::new(layout, SHEETS, 0));
    host.edit(|e| {
        assert!(host.edit(|_| panic!("second edit")).is_none());
        choose_one(e, 1);
        assert_eq!(selected_count0(e), 1);
        assert!(e.item_view().is(c"id", c"b"));
        e.original = e.items().duplicate();
        e.items_edit().remove(1);
        e.cancel_items(true);
        assert_eq!(e.items().count(), 2);
        for i in [-1, 2, i32::MAX] {
            choose_one(e, i);
            assert_eq!(e.item, -1);
            assert_eq!(selected_count0(e), 0);
        }
        switch_sheet(e, -1);
        e.original = e.items().duplicate();
        e.items_edit().remove(0);
        e.cancel_items(true);
        assert!(e.items().at(0).is(c"id", c"top"));
        host.closed.set(true);
        assert!(e.closed.get());
    })
    .unwrap();
    assert!(host.edit(|_| ()).is_none());
    ACTIVE_SHEET.set(saved)
}
