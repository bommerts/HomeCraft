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

fn page_prompt(layout: PlanRef<'_>, current: i32, include_master: bool) -> ChoicePrompt {
    let mut rows = Vec::new();
    if include_master {
        rows.push(ListChoice::new(
            c"0   Page Template",
            c"Items repeated on each page",
            0,
            true,
        ))
    }
    for page in layout.field(c"sheets").children() {
        let mut text = [0; 1280];
        let parts = [
            page.text(c"number").to_bytes(),
            b"   ",
            page.text(c"name").to_bytes(),
        ];
        for (ch, &byte) in text[..1279].iter_mut().zip(parts.into_iter().flatten()) {
            *ch = byte as i8
        }
        rows.push(ListChoice::new(
            fixed_cstr(&text),
            page.text(c"description"),
            rows.len() as i32,
            true,
        ))
    }
    let title: &[u16] = if include_master {
        wide_str!("Go To Layout Page")
    } else {
        wide_str!("Choose Layout Page")
    };
    let index = current
        .saturating_add(i32::from(include_master))
        .clamp(0, rows.len().saturating_sub(1) as i32);
    ChoicePrompt::new(title, rows, index, wide_str!("Choose"))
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

fn selection_style(draft: PlanRef<'_>) -> SheetStyle {
    let color = if draft.is(c"color", c"gray") {
        PRINT_GRAY
    } else if draft.is(c"color", c"bw") {
        PRINT_BW
    } else {
        PRINT_COLOR
    };
    SheetStyle {
        color,
        fine: !draft.flag(c"weights"),
    }
}

fn output_fields(fields: &mut InspectorFields, draft: &mut PlanEdit<'_>, pdf: bool) {
    let style = OUTPUT_STYLE.get();
    let color = match style.color {
        PRINT_GRAY => c"gray",
        PRINT_BW => c"bw",
        _ => c"color",
    };
    draft.set_text(c"color", color);
    draft.set_flag(c"weights", !style.fine);
    fields
        .add(
            wide_str!("Output"),
            c"color",
            wide_str!("Print colors"),
            CHOICE,
        )
        .options(c"color=Color|gray=Grayscale|bw=Black and white");
    fields
        .add(
            wide_str!("Output"),
            c"weights",
            wide_str!("Use line weights"),
            CHECK_BOX,
        )
        .initial(1.0);
    if !pdf {
        fields
            .add(
                wide_str!("Output"),
                c"actual",
                wide_str!("Printer scaling"),
                CHOICE,
            )
            .options(c"scale=Actual size|fit=Fit to paper");
    }
}

fn plan_output_fields(drawing: PlanRef<'_>) -> InspectorFields {
    let mut levels = json::Owned::empty_array();
    let mut add = |id: &std::ffi::CStr, name: &std::ffi::CStr| {
        let mut entry = json::Owned::empty_object();
        entry.edit().set_text(c"id", id);
        entry.edit().set_text(c"name", name);
        levels.edit().append_owned(entry);
    };
    for level in drawing.field(c"levels").children() {
        add(level.id(), level.text(c"name"))
    }
    add(c"*", c"All floors (one page each)");
    let sets = drawing
        .field(c"layerSets")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_array);
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Plan"), c"levelId", wide_str!("Floor"), CHOICE)
        .items(levels);
    fields
        .add(
            wide_str!("Plan"),
            c"layerSetId",
            wide_str!("Layer set"),
            CHOICE,
        )
        .items(sets);
    fields.add(wide_str!("Plan"),c"scale",wide_str!("Drawing scale"),CHOICE).options(c"auto=Fit at standard scale|1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20");
    fields
        .add(wide_str!("Plan"), c"paper", wide_str!("Paper"), CHOICE)
        .options(PAPER_OPTIONS);
    fields
        .add(
            wide_str!("Plan"),
            c"orientation",
            wide_str!("Orientation"),
            CHOICE,
        )
        .options(PAPER_ORIENTATION);
    fields
        .add(
            wide_str!("Plan"),
            c"titleBlock",
            wide_str!("Border and title block"),
            CHECK_BOX,
        )
        .initial(1.0);
    fields
}

fn sheet_output_fields() -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Output"), c"mode", wide_str!("Pages"), CHOICE)
        .options(c"all=All nonempty pages|page=Current page|range=Page range");
    fields.add(
        wide_str!("Output"),
        c"range",
        wide_str!("Page range (1-3, 5, 7)"),
        LABEL,
    );
    fields
}

fn output_status(page: PlanRef<'_>, n: usize, frame: PaperFrame, ok: bool) -> Vec<u16> {
    let mut number = [0; 128];
    let mut title = [0; 512];
    write_wide(&mut number, page.text(c"number"));
    write_wide(&mut title, page.text(c"name"));
    let plural = if n > 1 { "s" } else { "" };
    let suffix = if ok { "" } else { "   Unavailable view" };
    let head = format!("{n} page{plural}   ");
    let tail = format!("\n{:.2} x {:.2} in{suffix}", frame.w, frame.h);
    head.encode_utf16()
        .chain(wide_content(&number).iter().copied())
        .chain("   ".encode_utf16())
        .chain(wide_content(&title).iter().copied())
        .chain(tail.encode_utf16())
        .chain([0])
        .collect()
}

struct PageOutput {
    owner: *mut c_void,
    document: DocumentMark,
    view: ViewMark,
    layout: Option<json::Owned>,
    page: i32,
    painting: std::cell::Cell<bool>,
}

impl PageOutput {
    /// # Safety
    /// Run on the editor thread with a live document and a modal owner
    /// which is a valid window or null.
    unsafe fn new(owner: *mut c_void, layout: Option<json::Owned>, page: i32) -> Option<Self> {
        Some(Self {
            owner,
            document: unsafe { DocumentMark::capture() }?,
            view: ViewMark::capture(),
            layout,
            page,
            painting: std::cell::Cell::new(false),
        })
    }

    /// # Safety
    /// The editor must be readable after returning from a modal callback.
    unsafe fn current(&self) -> bool {
        self.view.current()
            && (self.owner.is_null() || unsafe { IsWindow(self.owner) } != 0)
            && unsafe { self.document.current() }
    }

    /// # Safety
    /// The active drawing belongs to this request. No editor pointers
    /// escape the construction of a detached set of floor sheets.
    unsafe fn pages(&self, draft: PlanRef<'_>, use_pages: impl FnOnce(PlanRef<'_>)) {
        if let Some(layout) = &self.layout {
            use_pages(layout.view())
        } else {
            let quick =
                unsafe { quick_layout(PlanRef::from_raw(plan()), draft, PrintSelection::Floors) };
            use_pages(quick.as_ref().map_or(PlanRef::empty(), json::Owned::view))
        }
    }

    /// # Safety
    /// The inspector lends the DC for the duration of this diagram call.
    unsafe fn diagram(&self, dc: *mut c_void, mut rect: tagRECT, draft: PlanRef<'_>) {
        if dc.is_null() || self.painting.get() || !unsafe { self.current() } {
            return;
        }
        let _painting = TemporaryCell::new(&self.painting, true);
        let Some(_saved) = (unsafe { gdi::SavedDc::save(dc) }) else {
            return;
        };
        let mut tm = tagTEXTMETRICW::default();
        // SAFETY: the local rectangle and font metrics are writable for
        // these synchronous calls. The DC guard restores all drawing state.
        unsafe {
            FillRect(dc, &mut rect, GetSysColorBrush(12));
            GetTextMetricsW(dc, &mut tm);
        }
        let mut footer = rect;
        rect.bottom = rect
            .bottom
            .saturating_sub(tm.tmHeight.saturating_mul(2).saturating_add(8));
        footer.top = rect.bottom;
        let mut caption = wide_str!("No pages in this range").to_vec();
        // SAFETY: pages and settings are private, and the diagram guard
        // rejects recursive paints while the renderer uses the DC.
        unsafe {
            self.pages(draft, |layout| {
                let sheets = layout.field(c"sheets");
                let order = chosen_pages(sheets, self.page, draft);
                let Some(&index) = order.first() else { return };
                let page = sheets.at(index);
                if page.is_null() {
                    return;
                }
                let frame = frame_of(layout, page);
                let area = fit_rect(rect, frame, 1., v(0., 0.));
                let ok = render_sheet(dc, layout, page, area, selection_style(draft));
                caption = output_status(page, order.len(), frame, ok);
            })
        };
        // SAFETY: the caption is a private terminated vector, and remains
        // allocated until DrawTextW returns.
        unsafe {
            FillRect(dc, &mut footer, GetSysColorBrush(15));
            SetTextColor(dc, GetSysColor(18));
            SetBkMode(dc, 1);
            footer.top = footer.top.saturating_add(4);
            DrawTextW(dc, caption.as_mut_ptr(), -1, &mut footer, 1 | 2048 | 32768);
        }
    }

    /// # Safety
    /// Use on the editor thread with the private layout and validated
    /// page positions from this output request.
    unsafe fn save(&self, layout: PlanRef<'_>, order: &[i32], style: SheetStyle) {
        let _busy = EditorGuard::enter();
        let page = match order {
            [index] => layout.field(c"sheets").at(*index),
            _ => PlanRef::empty(),
        };
        let suggestion = pdf_suggestion(
            &DrawingPath::current(&app()),
            layout,
            page,
            self.layout.is_none(),
        )
        .unwrap_or_default();
        let Some(path) = (unsafe {
            choose_file(
                suggestion.units(),
                true,
                "pdf",
                "PDF documents (*.pdf)\0*.pdf\0",
            )
        }) else {
            return;
        };
        if !unsafe { self.current() } {
            return;
        }
        let ok = StagedFile::create(&path).is_some_and(|out| {
            let _cursor = WaitCursor::enter();
            out.write_with(|file| unsafe {
                self.current() && pdf_pages(file, layout, order, style) && self.current()
            })
        });
        if !ok && unsafe { self.current() } {
            unsafe {
                warning(self.owner,wide_ptr!("Could not save the complete PDF. Check each page for unavailable views or items."))
            };
        }
    }

    /// # Safety
    /// Use the editor's active drawing and the private pages belonging to
    /// this request. The print service owns the printer session.
    unsafe fn deliver(&self, layout: PlanRef<'_>, order: &[i32], pdf: bool, draft: PlanRef<'_>) {
        if !unsafe { self.current() } {
            return;
        }
        let style = selection_style(draft);
        OUTPUT_STYLE.set(style);
        if pdf {
            unsafe { self.save(layout, order, style) }
        } else if !unsafe {
            print_sheets(
                self.owner,
                layout,
                order,
                !draft.is(c"actual", c"fit"),
                style,
            )
        } && unsafe { self.current() }
        {
            unsafe {
                warning(
                    self.owner,
                    wide_ptr!("The printer could not complete this sheet set."),
                )
            };
        }
    }

    /// # Safety
    /// Run on the editor thread. The options and registration live for
    /// the entire sequence, including a retry after an invalid range.
    unsafe fn choose(self, mut fields: InspectorFields, mut draft: json::Owned, pdf: bool) {
        let quick = self.layout.is_none();
        let title: &[u16] = match (quick, pdf) {
            (true, true) => wide_str!("Export Floor Plan as PDF"),
            (true, false) => wide_str!("Print Floor Plan"),
            (false, true) => wide_str!("Export Layout as PDF"),
            (false, false) => wide_str!("Print Layout"),
        };
        output_fields(&mut fields, &mut draft.edit(), pdf);
        if quick && draft.view().flag(c"mono") {
            draft.edit().set_text(c"color", c"bw");
        }
        let job = std::rc::Rc::new(self);
        let Some(context) = InspectorContext::register(job.clone()) else {
            return;
        };
        while unsafe { job.current() } {
            let options = Inspector {
                owner: job.owner,
                diagram: Some(output_preview),
                context: context.token(),
                ..Default::default()
            };
            if !unsafe { fields.edit_using(title, &mut draft, options) }
                || !unsafe { job.current() }
            {
                return;
            }
            let choice = draft.view();
            let mut retry = false;
            // SAFETY: both the order and the page collection are resolved
            // from this job after the modal settings dialog returns.
            unsafe {
                job.pages(choice,|layout|{
                let selection=if quick{PlanRef::empty()}else{choice};
                let order=chosen_pages(layout.field(c"sheets"),job.page,selection);
                if !order.is_empty(){
                    job.deliver(layout,&order,pdf,choice);
                    return
                }
                retry=!quick;
                let message=if quick{
                    wide_ptr!("Choose a floor or a set of 1 to 128 floors.")
                }else if choice.is(c"mode",c"page"){
                    wide_ptr!("Select a numbered page first.")
                }else if choice.is(c"mode",c"range")||(choice.field(c"mode").is_null()&&!choice.text(c"range").is_empty()){
                    wide_ptr!("Enter page numbers or ranges within this set, for example 1-3, 5.")
                }else{
                    wide_ptr!("There are no pages with anything on them. Choose a specific page or range to print blank pages.")
                };
                if job.current(){warning(job.owner,message)}
            })
            };
            if !retry {
                return;
            }
        }
    }
}

/// # Safety
/// The inspector lends the diagram DC and draft during this callback.
/// Its numeric context is looked up on the registering thread only.
unsafe extern "C" fn output_preview(
    dc: *mut c_void,
    rect: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let Some(job) = InspectorContext::<PageOutput>::lookup(ctx) else {
        return;
    };
    if job.painting.get() {
        return;
    }
    let Some(copy) = unsafe { PlanRef::from_raw(draft) }.duplicate() else {
        return;
    };
    unsafe { job.diagram(dc, rect, copy.view()) };
}

/// # Safety
/// Run on the editor thread with a live owner or null. The layout must
/// be fully detached from the active drawing before opening a dialog.
unsafe fn output_layout(
    owner: *mut c_void,
    layout: json::Owned,
    page: i32,
    pdf: bool,
    current: bool,
) {
    let count = layout.view().field(c"sheets").count();
    if count == 0 {
        if !pdf {
            unsafe { quick_output(owner, PRINT_PLAN) }
        }
        return;
    }
    if count > 128 {
        unsafe { warning(owner, wide_ptr!("Choose a layout with up to 128 pages.")) };
        return;
    }
    let Some(mut job) = (unsafe { PageOutput::new(owner, Some(layout), page) }) else {
        return;
    };
    let mut draft = json::Owned::empty_object();
    if current {
        let Some(layout) = job.layout.as_ref() else {
            return;
        };
        if page < 0 {
            job.page = unsafe { page_prompt(layout.view(), 0, false).show(owner) };
        }
        if layout.view().field(c"sheets").at(job.page).is_null() {
            return;
        }
        draft.edit().set_text(c"mode", c"page");
    }
    unsafe { job.choose(sheet_output_fields(), draft, pdf) };
}

/// # Safety
/// The editor lends a live owner and a readable layout for the copy.
#[no_mangle]
pub unsafe extern "C" fn sheet_output(
    owner: *mut c_void,
    layout: *mut Json,
    page: i32,
    pdf: bool,
    current: bool,
) {
    if !on_editor_thread() {
        return;
    }
    let draft = unsafe { PlanRef::from_raw(layout) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    unsafe { output_layout(owner, draft, page, pdf, current) }
}

#[test]
fn output_caption_preserves_paper_dimensions_and_reserves_space_for_failure_text() {
    let mut page = json::Owned::empty_object();
    page.edit().set_text(c"number", c"A-1");
    page.edit().set_text(c"name", c"First floor");
    let frame = frame_of(PlanRef::empty(), page.view());
    let text = output_status(page.view(), 1, frame, true);
    assert_eq!(
        String::from_utf16_lossy(wide_content(&text)),
        format!(
            "1 page   A-1   First floor\n{:.2} x {:.2} in",
            frame.w, frame.h
        )
    );
    page.edit()
        .set_text(c"name", &std::ffi::CString::new("名".repeat(2000)).unwrap());
    let text = output_status(page.view(), 128, frame, false);
    assert_eq!(text.last(), Some(&0));
    assert!(String::from_utf16(wide_content(&text))
        .unwrap()
        .ends_with("   Unavailable view"));
    assert!(text.len() <= 768);
}

const PAPER_OPTIONS:&std::ffi::CStr=c"letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH E|a4=A4|a3=A3|a2=A2|a1=A1";

const PAPER_ORIENTATION: &std::ffi::CStr = c"landscape=Landscape|portrait=Portrait";

const TITLE_STRIP: &std::ffi::CStr = c"auto=Automatic|right=Right|bottom=Bottom|none=None";

fn drawing_sheet_fields() -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Drawing sheet"),
            c"paper",
            wide_str!("Paper size"),
            CHOICE,
        )
        .options(PAPER_OPTIONS);
    fields
        .add(
            wide_str!("Drawing sheet"),
            c"orientation",
            wide_str!("Orientation"),
            CHOICE,
        )
        .options(PAPER_ORIENTATION);
    fields.add(wide_str!("Drawing sheet"),c"scale",wide_str!("Drawing scale"),CHOICE).initial(4.0).options(c"1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|1:20");
    fields
        .add(
            wide_str!("Drawing sheet"),
            c"titleBlock",
            wide_str!("Include title block"),
            CHECK_BOX,
        )
        .initial(1.0);
    fields.add(
        wide_str!("Drawing sheet"),
        c"mono",
        wide_str!("Black and white"),
        CHECK_BOX,
    );

    fields
}

/// # Safety
/// The native owner must be a live editor window or null.
#[no_mangle]
pub unsafe extern "C" fn setup_drawing_sheet(owner: *mut c_void) -> bool {
    let Some(mark) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let view = ViewMark::capture();
    let mut setup = drawing_sheet_settings(unsafe { PlanRef::from_raw(plan()) });
    let options = Inspector {
        owner,
        ..Default::default()
    };
    // SAFETY: the modal dialog edits only the detached settings. The
    // original drawing and view are rechecked after nested callbacks.
    if !unsafe {
        drawing_sheet_fields().edit_using(wide_str!("Drawing Sheet Setup"), &mut setup, options)
    } || !view.current()
        || !unsafe { mark.current() }
    {
        return false;
    }
    unsafe { PlanEdit::from_raw(plan()) }.replace(c"drawingSheet", setup);
    unsafe { changed(true) };
    true
}

struct SheetPreview {
    drawing: DrawingMark,
    view: ViewMark,
    layout: json::Owned,
    page: i32,
    quick: bool,
    fit: bool,
    controls: DialogLayout,
}

impl SheetPreview {
    fn current(&self) -> bool {
        self.drawing.current() && self.view.current()
    }

    /// # Safety
    /// Called on the editor thread by the registered dialog. Measuring a
    /// quick page reads the active drawing and restores its viewport.
    unsafe fn update(&mut self, window: DialogWindow<'_>) {
        if !window.is_live() {
            return;
        }
        if !self.current() {
            window.end_with(0);
            return;
        }
        if self.quick {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let setup = drawing_sheet_settings(drawing);
            let Some(layout) = (unsafe {
                quick_layout(
                    drawing,
                    setup.view(),
                    PrintSelection::Drawing { fit: self.fit },
                )
            }) else {
                window.end_with(0);
                return;
            };
            self.layout = layout;
        }
        let count = self.layout.view().field(c"sheets").count();
        window.enable_child(12, self.page > 0);
        window.enable_child(13, self.page < count - 1);
        window.enable_child(14, self.quick);
        if self.quick {
            window.show_child(15)
        } else {
            window.hide_child(15)
        }
        window.select_combo(18, OUTPUT_STYLE.get().color);
        window.check(19, !OUTPUT_STYLE.get().fine);
        window.invalidate_child(10);
    }

    /// # Safety
    /// Only the validated owner-draw notification lends its DC for this call.
    unsafe fn paint(&self, window: DialogWindow<'_>, mut item: tagDRAWITEMSTRUCT) {
        unsafe { FillRect(item.hDC, &mut item.rcItem, GetSysColorBrush(12)) };
        if !self.current() {
            return;
        }
        let layout = self.layout.view();
        let pages = layout.field(c"sheets");
        let page = pages.at(self.page);
        if page.is_null() {
            return;
        }
        let frame = frame_of(layout, page);
        let area = fit_rect(item.rcItem, frame, 1., v(0., 0.));
        // SAFETY: the registered form owns the immutable pages. The
        // renderer borrows them and the drawing DC for this callback only.
        let ok = unsafe { render_sheet(item.hDC, layout, page, area, OUTPUT_STYLE.get()) };
        let state = if !ok {
            c"Unavailable view or item"
        } else if self.quick {
            page.field(c"items").at(0).text(c"scale")
        } else {
            c""
        };
        let head = format!("{} / {}    ", self.page + 1, pages.count());
        let size = format!("    {:.2} x {:.2} in    ", frame.w, frame.h);
        let info = sheet_caption::<1024>(&[
            head.as_bytes(),
            page.text(c"number").to_bytes(),
            b"    ",
            page.text(c"name").to_bytes(),
            size.as_bytes(),
            state.to_bytes(),
        ]);
        window.child_text(11, &info);
    }

    /// # Safety
    /// The registered preview dialog supplies native message parameters
    /// and takes the form out of dispatch until this call returns.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        let h = window.handle;
        if msg == 272 {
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
            self.controls = unsafe { dialog_layout(h, &anchors) };
            window.combo(
                18,
                [
                    wide_str!("Color") as &[u16],
                    wide_str!("Grayscale"),
                    wide_str!("Black and white"),
                ],
                OUTPUT_STYLE.get().color,
            );
            unsafe { self.update(window) };
            return 1;
        }
        if unsafe { resize_dialog(h, self.controls, msg, wp, lp) } {
            return 1;
        }
        if msg == 43 && wp == 10 {
            let Some(item) = (unsafe { window.draw_item(wp, lp) }) else {
                return 0;
            };
            unsafe { self.paint(window, item) };
            return 1;
        }
        if msg != 273 {
            return 0;
        }
        let id = wp as u16;
        if id == 1 || id == 2 {
            window.end_with(1);
            return 1;
        }
        if !self.current() {
            window.end_with(0);
            return 1;
        }
        match id {
            12 => self.page = (self.page - 1).max(0),
            13 => {
                if self.page < self.layout.view().field(c"sheets").count() - 1 {
                    self.page += 1
                }
            }
            14 if self.quick => {
                if unsafe { setup_drawing_sheet(h) } && self.drawing.same_drawing() {
                    if let Some(mark) = DrawingMark::capture() {
                        self.drawing = mark;
                    }
                }
            }
            15 if self.quick => self.fit = window.checked(15),
            16 | 17 => unsafe {
                if let Some(draft) = self.layout.view().duplicate() {
                    output_layout(h, draft, self.page, id == 16, false)
                }
            },
            18 if (wp >> 16) as u16 == 1 => {
                if let Some(color @ 0..=2) = window.combo_index(18) {
                    OUTPUT_STYLE.set(SheetStyle {
                        color,
                        ..OUTPUT_STYLE.get()
                    });
                }
            }
            19 => OUTPUT_STYLE.set(SheetStyle {
                fine: !window.checked(19),
                ..OUTPUT_STYLE.get()
            }),
            _ => return 0,
        }
        unsafe { self.update(window) };
        1
    }
}

/// # Safety
/// Run on the editor thread with a live owner. The form and its detached
/// pages are released when the last in-flight notification unwinds.
unsafe fn open_preview(owner: *mut c_void, layout: Option<json::Owned>, page: i32) {
    let Some(drawing) = DrawingMark::capture() else {
        return;
    };
    let count = layout
        .as_ref()
        .map_or(0, |l| l.view().field(c"sheets").count());
    let preview = SheetPreview {
        drawing,
        view: ViewMark::capture(),
        quick: layout.is_none(),
        layout: layout.unwrap_or_else(json::Owned::empty_object),
        page: page.clamp(0, (count - 1).max(0)),
        fit: false,
        controls: DialogLayout::default(),
    };
    unsafe { run_form(owner, 211, preview, SheetPreview::message) };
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

/// # Safety
/// Run on the editor thread with a live owner window or null.
#[no_mangle]
pub unsafe extern "C" fn quick_output(owner: *mut c_void, cmd: i32) {
    if cmd == LY_PREVIEW {
        unsafe { open_preview(owner, None, 0) };
        return;
    }
    let Some(job) = (unsafe { PageOutput::new(owner, None, 0) }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let mut setup = drawing_sheet_settings(drawing);
    setup.edit().set_text(
        c"levelId",
        drawing.field(c"levels").at(app().level.get()).id(),
    );
    setup
        .edit()
        .set_text(c"layerSetId", drawing.text(c"activeLayerSet"));
    let fields = plan_output_fields(drawing);
    if !unsafe { print_scale_fits(drawing, setup.view()) } {
        setup.edit().set_text(c"scale", c"auto");
    }
    unsafe { job.choose(fields, setup, cmd == LY_PLAN_PDF) };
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
    link: Option<DialogLink>,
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
            link: None,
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

/// Match the fixed UTF-8 caption limits used by the native controls,
/// including priority for the beginning of a long page or item name.
fn sheet_caption<const N: usize>(parts: &[&[u8]]) -> [u16; N] {
    let mut bytes = [0i8; N];
    let mut out = [0; N];
    for (slot, byte) in bytes
        .iter_mut()
        .take(N.saturating_sub(1))
        .zip(parts.iter().flat_map(|s| s.iter()))
    {
        *slot = *byte as i8;
    }
    write_wide(&mut out, fixed_cstr(&bytes));
    out
}

impl SheetEditor {
    fn status_text(&self, library: PlanRef<'_>, ok: bool, stale: bool) -> [u16; 1200] {
        let page = self.page_view();
        let b = frame_of(self.layout.view(), page);
        let basic = c"Drag to move or resize. Alt+drag pans inside a plan. Use the wheel to zoom.";
        let tip = if !ok {
            c"A view or picture is unavailable. Relink or remove it before export."
        } else if self.placing {
            c"Click to position the view. Esc keeps the suggested position."
        } else if stale {
            c"The model has changed. Update the selected view to see the latest drawing."
        } else if self.tool != LY_SELECT {
            library
                .field(c"actions")
                .children()
                .find(|a| command_for(library, a.id().to_bytes()) == self.tool)
                .map_or(basic, |a| a.text(c"hint"))
        } else {
            basic
        };
        let dimensions = format!(
            "    {:.2} x {:.2} in    {:.0}%    {} selected\n",
            b.w,
            b.h,
            100. * self.zoom,
            selected_count0(self)
        );
        sheet_caption(&[
            page.text(c"number").to_bytes(),
            b"   ",
            page.text(c"name").to_bytes(),
            dimensions.as_bytes(),
            tip.to_bytes(),
        ])
    }

    fn page_label(&self, index: usize) -> [u16; 1024] {
        if index == 0 {
            return sheet_caption(&[b"0   Page Template"]);
        }
        let page = self.layout.view().field(c"sheets").at(index as i32 - 1);
        sheet_caption(&[
            page.text(c"number").to_bytes(),
            b"   ",
            page.text(c"name").to_bytes(),
        ])
    }

    fn item_label(&self, index: usize) -> [u16; 1024] {
        let row = self.items().at(index as i32);
        let prefix = if is_hidden(self.layout.view(), row) {
            "(Hidden) "
        } else {
            ""
        };
        let title = row.text(if row.has(c"text") { c"text" } else { c"title" });
        sheet_caption(&[
            prefix.as_bytes(),
            sheet_item_label(row).to_bytes(),
            b"   ",
            title.to_bytes(),
        ])
    }

    fn update_controls(
        &self,
        window: DialogWindow<'_>,
        pages: TextList<'_>,
        items: TextList<'_>,
        undo: bool,
        redo: bool,
    ) -> Option<()> {
        let total = self.layout.view().field(c"sheets").count();
        pages.rebuild_ordered(
            total as usize + 1,
            |i| self.page_label(i),
            Some(self.page + 1),
            None,
        )?;
        items.rebuild_ordered(
            self.items().count() as usize,
            |i| self.item_label(i),
            Some(self.item),
            Some(&self.selected),
        )?;
        let item = self.item_view();
        let scaled = item.is(c"kind", c"plan") || item.is(c"kind", c"elevation");
        window.enable_child(24, scaled);
        window.select_combo(24, if scaled { scale_of(item) as i32 } else { -1 });
        window.enable_child(19, !item.is_null());
        window.enable_child(20, scaled);
        window.enable_child(21, selected_count0(self) > 0);
        let actions = [LY_AFTER, LY_COPY, LY_DELETE, LY_UP, LY_DOWN, LY_SHEET_SETUP];
        for (k, cmd) in actions.into_iter().enumerate() {
            window.enable_child(13 + k as i32, page_available(cmd, self.page, total))
        }
        for id in 39..=41 {
            window.enable_child(id, total > 0)
        }
        window.enable_child(36, undo);
        window.enable_child(37, redo);
        window.check(38, self.snap);
        window.select_combo(
            35,
            if self.tool == LY_SELECT {
                0
            } else {
                self.tool - LY_TEXT + 1
            },
        );
        window.is_live().then_some(())
    }

    fn tool_labels(library: PlanRef<'_>) -> Vec<[u16; 256]> {
        std::iter::once(sheet_caption(&[b"Select"]))
            .chain((LY_TEXT..=LY_REVISIONS).map(|cmd| {
                let mut name = [0; 256];
                write_wide(&mut name, action_label(library, cmd));
                name
            }))
            .collect()
    }
    fn scale_labels() -> Vec<[u16; 128]> {
        scales
            .iter()
            .enumerate()
            .map(|(i, scale)| {
                sheet_caption(&[
                    scale.name.text().to_bytes(),
                    if i < 9 { b" in per ft" } else { b"" },
                ])
            })
            .collect()
    }
}

/// # Safety
/// The sheet editor and current document are on the UI thread.
unsafe fn sheet_status(e: &SheetEditor, ok: bool) {
    let Some(window) = e.link.as_ref().and_then(DialogLink::window) else {
        return;
    };
    let stale = ok && !e.placing && unsafe { sheet_plot_stale(e.item_view()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let text = e.status_text(library, ok, stale);
    window.child_text(26, &text);
}

/// # Safety
/// The registered sheet resource owns standard Unicode list boxes at
/// IDs 10 and 11. The host excludes edits while these controls redraw.
unsafe fn reload_sheet(e: &mut SheetEditor) {
    let Some(window) = e.link.as_ref().and_then(DialogLink::window) else {
        return;
    };
    let Some(pages) = (unsafe { TextList::attach(window, 10) }) else {
        return;
    };
    let Some(items) = (unsafe { TextList::multiple(window, 11) }) else {
        return;
    };
    let doc = app().doc.get();
    if e.update_controls(
        window,
        pages,
        items,
        doc.current > 0,
        doc.current < doc.last,
    )
    .is_some()
    {
        window.invalidate_child(25);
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

/// # Safety
/// Only private drafts may be lent to the modal inspector. Revalidate
/// the original document and workspace before applying accepted fields.
unsafe fn inspect_sheet_fields(
    owner: *mut c_void,
    title: &[u16],
    mut fields: InspectorFields,
    draft: &mut json::Owned,
) -> bool {
    let Some(mark) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let view = ViewMark::capture();
    let options = Inspector {
        owner,
        ..Default::default()
    };
    let accepted = unsafe { fields.edit_using(title, draft, options) };
    accepted
        && view.current()
        && (owner.is_null() || unsafe { IsWindow(owner) } != 0)
        && unsafe { mark.current() }
}

/// # Safety
/// Use on the editor thread with a live modal owner and a private draft.
pub(crate) unsafe fn edit_title_block(owner: *mut c_void, draft: &mut json::Owned) -> bool {
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Project"),
        c"project",
        wide_str!("Project"),
        LABEL,
    );
    fields.add(
        wide_str!("Project"),
        c"address",
        wide_str!("Address"),
        LABEL,
    );
    fields.add(wide_str!("Project"), c"client", wide_str!("Client"), LABEL);
    fields.add(
        wide_str!("Project"),
        c"designer",
        wide_str!("Designer"),
        LABEL,
    );
    fields.add(
        wide_str!("Project"),
        c"company",
        wide_str!("Company"),
        LABEL,
    );
    fields.add(wide_str!("Project"), c"phone", wide_str!("Phone"), LABEL);
    fields.add(
        wide_str!("Project"),
        c"date",
        wide_str!("Date (blank for today)"),
        LABEL,
    );
    fields.add(
        wide_str!("Project"),
        c"revision",
        wide_str!("Revision"),
        LABEL,
    );
    fields.add(wide_str!("Project"), c"notes", wide_str!("Notes"), LABEL);

    unsafe { inspect_sheet_fields(owner, wide_str!("Title Block"), fields, draft) }
}

/// # Safety
/// The native caller must keep the editable block live and exclusive
/// through the dialog. The dialog receives a separate copy.
#[no_mangle]
pub unsafe extern "C" fn title_block_dialog(owner: *mut c_void, block: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(mut draft) = unsafe { PlanRef::from_raw(block) }.duplicate() else {
        return false;
    };
    unsafe {
        edit_title_block(owner, &mut draft) && PlanEdit::from_raw(block).replace_contents(draft)
    }
}

fn paper_fields(command: i32) -> InspectorFields {
    let mut fields = InspectorFields::default();
    match command {
        LY_SETUP => {
            fields
                .add(
                    wide_str!("Layout Pages"),
                    c"paper",
                    wide_str!("Paper size"),
                    CHOICE,
                )
                .initial(4.0)
                .options(PAPER_OPTIONS);
            fields
                .add(
                    wide_str!("Layout Pages"),
                    c"orientation",
                    wide_str!("Orientation"),
                    CHOICE,
                )
                .options(PAPER_ORIENTATION);
            fields
                .add(
                    wide_str!("Layout Pages"),
                    c"strip",
                    wide_str!("Title strip"),
                    CHOICE,
                )
                .options(TITLE_STRIP);
            fields
                .add(
                    wide_str!("Layout Pages"),
                    c"margin",
                    wide_str!("Border margin"),
                    PAPER_LENGTH,
                )
                .range(0.5, 0.1, 2.0);
            fields
                .add(
                    wide_str!("Layout Pages"),
                    c"_note",
                    wide_str!("Apply changes to"),
                    READ_FIELD,
                )
                .options(c"Every layout page");
        }
        LY_PAGE_SETUP => {
            fields
                .add(
                    wide_str!("Paper"),
                    c"paper",
                    wide_str!("Default paper"),
                    CHOICE,
                )
                .initial(4.0)
                .options(PAPER_OPTIONS);
            fields
                .add(
                    wide_str!("Paper"),
                    c"orientation",
                    wide_str!("Orientation"),
                    CHOICE,
                )
                .options(PAPER_ORIENTATION);
            fields.add(
                wide_str!("Paper"),
                c"apply",
                wide_str!("Apply paper to existing pages"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Paper"),
                    c"strip",
                    wide_str!("Title strip"),
                    CHOICE,
                )
                .options(TITLE_STRIP);
            fields
                .add(
                    wide_str!("Paper"),
                    c"margin",
                    wide_str!("Margin"),
                    PAPER_LENGTH,
                )
                .range(0.5, 0.1, 2.0);
            fields
                .add(
                    wide_str!("Paper"),
                    c"border",
                    wide_str!("Draw border"),
                    CHECK_BOX,
                )
                .initial(1.0);
        }
        _ => {
            fields.add(wide_str!("Page"), c"name", wide_str!("Page title"), LABEL);
            fields.add(
                wide_str!("Page"),
                c"description",
                wide_str!("Description"),
                LABEL,
            );
            fields.add(
                wide_str!("Page"),
                c"number",
                wide_str!("Page number"),
                LABEL,
            );
            fields.add(
                wide_str!("Page"),
                c"customNumber",
                wide_str!("Keep custom number"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("Page"),
                    c"inTable",
                    wide_str!("Include in page table"),
                    CHECK_BOX,
                )
                .initial(1.0);
            fields.add(
                wide_str!("Page"),
                c"noMaster",
                wide_str!("Hide page template"),
                CHECK_BOX,
            );
            fields
                .add(wide_str!("Page"), c"paper", wide_str!("Paper"), CHOICE)
                .initial(4.0)
                .options(PAPER_OPTIONS);
            fields
                .add(
                    wide_str!("Page"),
                    c"orientation",
                    wide_str!("Orientation"),
                    CHOICE,
                )
                .options(PAPER_ORIENTATION);
        }
    }
    fields
}

fn page_setup_draft(defaults: PlanRef<'_>, current: PlanRef<'_>) -> Option<json::Owned> {
    let mut draft = defaults.duplicate()?;
    for key in [c"paper", c"orientation"] {
        draft.edit().set_text(key, current.text(key));
    }
    Some(draft)
}

/// Changing only the border or title strip leaves every page's individual
/// paper size and orientation intact.
fn apply_page_setup(layout: &mut PlanEdit<'_>, before: PlanRef<'_>, after: PlanRef<'_>) -> bool {
    let mut resize = false;
    for key in [c"paper", c"orientation", c"strip", c"margin"] {
        let field = after.field(key);
        if field.is_null() || field.stamp(0) == before.field(key).stamp(0) {
            continue;
        }
        let Some(value) = field.duplicate() else {
            continue;
        };
        layout.field(c"defaults").replace(key, value);
        resize = true;
        if key == c"paper" || key == c"orientation" {
            let mut pages = layout.field(c"sheets");
            for i in 0..pages.view().count() {
                if let Some(copy) = field.duplicate() {
                    pages.at(i).replace(key, copy);
                }
            }
        }
    }
    resize
}

fn apply_page_information(old: PlanRef<'_>, draft: &mut PlanEdit<'_>) -> bool {
    let number = fixed_text::<1024>(old.text(c"number"));
    let old_paper = fixed_text::<64>(old.text(c"paper"));
    if draft.view().text(c"number").is_empty() {
        draft.unset(c"customNumber");
    } else if !draft.view().is(c"number", fixed_cstr(&number)) {
        draft.set_flag(c"customNumber", true);
    }
    if draft.view().text(c"name").is_empty() {
        draft.set_text(c"name", c"Sheet");
    }
    !draft.view().is(c"paper", fixed_cstr(&old_paper))
        || old.is(c"orientation", c"landscape") != draft.view().is(c"orientation", c"landscape")
}

impl SheetEditor {
    /// # Safety
    /// The active drawing and its projection caches remain available for
    /// recalculating the size of plans placed on this detached layout.
    unsafe fn apply_paper(&mut self, all: bool) {
        if all {
            for i in 0..self.layout.view().field(c"sheets").count() {
                unsafe { PaperEdit::Page(self.layout.edit(), i).adjust() }
            }
        }
        rebuild_master(self);
        unsafe { PaperEdit::Template(self.layout.edit(), self.master.view()).adjust() };
        home_sheet(self)
    }
}

/// # Safety
/// The editor thread owns the tab and the active drawing. The page may
/// only be changed after the modal edit returns to the same live tab.
unsafe fn page_properties(e: &mut SheetEditor, cmd: i32) -> bool {
    if cmd == LY_TITLE || (cmd == LY_PAGE_INFO && e.page < 0) {
        let Some(mut block) = e.layout.view().field(c"titleBlock").duplicate() else {
            return false;
        };
        if !unsafe { edit_title_block(e.owner, &mut block) } || !e.current() {
            return false;
        }
        e.layout.edit().replace(c"titleBlock", block);
        return true;
    }
    let defaults = e.layout.view().field(c"defaults");
    let title: &[u16] = match cmd {
        LY_SETUP => wide_str!("Drawing Sheet Setup"),
        LY_PAGE_SETUP => wide_str!("Layout Page Setup"),
        _ if e.page >= 0 => wide_str!("Layout Page Information"),
        _ => return false,
    };
    let Some(mut draft) = (match cmd {
        LY_SETUP => page_setup_draft(defaults, e.page_view()),
        LY_PAGE_SETUP => defaults.duplicate(),
        _ => e.page_view().duplicate(),
    }) else {
        return false;
    };
    if !unsafe { inspect_sheet_fields(e.owner, title, paper_fields(cmd), &mut draft) }
        || !e.current()
    {
        return false;
    }
    match cmd {
        LY_SETUP => {
            let Some(before) = page_setup_draft(e.layout.view().field(c"defaults"), e.page_view())
            else {
                return false;
            };
            if apply_page_setup(&mut e.layout.edit(), before.view(), draft.view()) {
                unsafe { e.apply_paper(true) }
            }
        }
        LY_PAGE_SETUP => {
            let apply = draft.view().flag(c"apply");
            draft.edit().unset(c"apply");
            if apply {
                let mut pages = e.layout.edit().into_field(c"sheets");
                for i in 0..pages.view().count() {
                    let mut page = pages.at(i);
                    for key in [c"paper", c"orientation"] {
                        page.set_text(key, draft.view().text(key));
                    }
                }
            }
            e.layout.edit().replace(c"defaults", draft);
            unsafe { e.apply_paper(apply) };
        }
        _ => {
            let resize = apply_page_information(e.page_view(), &mut draft.edit());
            if !e
                .layout
                .edit()
                .field(c"sheets")
                .at(e.page)
                .replace_contents(draft)
            {
                return false;
            }
            if resize {
                unsafe { PaperEdit::Page(e.layout.edit(), e.page).adjust() }
            }
            renumber_sheets(&mut e.layout.edit().field(c"sheets"));
            home_sheet(e);
        }
    }
    true
}

#[test]
fn global_margin_edits_leave_individual_sheet_sizes_alone() {
    let mut layout=json::Owned::from_bytes(br#"{"defaults":{"paper":"a4","orientation":"landscape"},"sheets":[{"paper":"a3","orientation":"portrait"},{"paper":"letter","orientation":"landscape"}]}"#).unwrap();
    let before = page_setup_draft(
        layout.view().field(c"defaults"),
        layout.view().field(c"sheets").at(0),
    )
    .unwrap();
    let mut after = before.view().duplicate().unwrap();
    after.edit().set_number(c"margin", 0.375);
    assert!(apply_page_setup(
        &mut layout.edit(),
        before.view(),
        after.view()
    ));
    let pages = layout.view().field(c"sheets");
    assert!(pages.at(0).is(c"paper", c"a3") && pages.at(1).is(c"paper", c"letter"));
    assert!(layout.view().field(c"defaults").is(c"paper", c"a4"));
    after.edit().set_text(c"orientation", c"landscape");
    assert!(apply_page_setup(
        &mut layout.edit(),
        before.view(),
        after.view()
    ));
    assert!(layout
        .view()
        .field(c"sheets")
        .children()
        .all(|s| s.is(c"orientation", c"landscape")));
}

#[test]
fn custom_page_numbers_and_empty_titles_follow_the_edited_page() {
    let before =
        json::Owned::from_bytes(br#"{"name":"Front","number":"A-1","paper":"a4"}"#).unwrap();
    let mut draft = before.view().duplicate().unwrap();
    draft.edit().set_text(c"number", c"X-5");
    draft.edit().set_text(c"name", c"");
    assert!(!apply_page_information(before.view(), &mut draft.edit()));
    assert!(draft.view().flag(c"customNumber") && draft.view().is(c"name", c"Sheet"));
    draft.edit().unset(c"number");
    draft.edit().set_text(c"paper", c"a3");
    assert!(apply_page_information(before.view(), &mut draft.edit()));
    assert!(!draft.view().flag(c"customNumber"));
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

fn refresh_primary(e: &mut SheetEditor) {
    if e.item_index(e.item).is_some_and(|i| e.selected[i]) {
        return;
    }
    e.item = e
        .selected
        .iter()
        .take(e.items().count() as usize)
        .position(|&on| on)
        .map_or(-1, |i| i as i32);
}

#[derive(PartialEq, Eq, Debug)]
enum PasteError {
    Full,
    Pictures,
}

impl SheetEditor {
    fn copy_rows(&mut self, store: PlanRef<'_>) -> bool {
        let mut rows = json::Owned::empty_array();
        for (item, &selected) in self.items().children().zip(&self.selected) {
            if !selected {
                continue;
            }
            let Some(row) = item.duplicate() else {
                return false;
            };
            if !rows.edit().append_owned(row) {
                return false;
            }
        }
        let Some(pictures) =
            gather_pictures(self.layout.view().field(c"_pictures"), store, rows.view())
        else {
            return false;
        };
        self.clipboard = rows;
        self.clip_images = pictures;
        true
    }
    fn paste_rows(&mut self, store: PlanRef<'_>, hold: bool) -> Result<(), PasteError> {
        let count = self.items().count();
        let clip = self.clipboard.view();
        if self.items().kind() != ARRAY || clip.count() == 0 {
            return Ok(());
        }
        if clip.count() > self.selected.len() as i32 - count {
            return Err(PasteError::Full);
        }
        let shift = !hold && !self.items().find_id(clip.at(0).id()).is_null();
        let delta = if shift { v(0.25, 0.25) } else { v(0., 0.) };
        let Some(mut items) = clip.duplicate() else {
            return Err(PasteError::Full);
        };
        if !transfer_pictures(
            self.layout.edit(),
            store,
            items.edit(),
            self.clip_images.view(),
        ) {
            return Err(PasteError::Pictures);
        }
        choose_one(self, -1);
        let prefix = if self.page < 0 { b'm' } else { b'i' };
        for (slot, mut row) in items.edit().take_rows().into_iter().enumerate() {
            let index = count + slot as i32;
            row.edit().unset(c"id");
            let mut list = self.items_edit();
            let mut added = list.append_object();
            added.set_text(c"id", &entity_name(prefix));
            added.merge(row);
            let position = add(added.view().xy(), delta);
            added.set_xy(position);
            self.item = index;
            self.selected[index as usize] = true;
        }
        Ok(())
    }
    fn stack_items(&mut self, front: bool) {
        let items = self.items();
        let n = items.count() as usize;
        if items.kind() != ARRAY || n > self.selected.len() {
            return;
        }
        let selected: std::collections::HashSet<_> = items
            .children()
            .zip(&self.selected)
            .filter_map(|(row, &on)| on.then_some(row.as_ptr()))
            .collect();
        let total = selected.len();
        if total == 0 {
            return;
        }
        // Retain the order within both groups. An item's identity does
        // not depend on the array slot in which it currently appears.
        self.items_edit()
            .stable_order_by(|item| selected.contains(&item.as_ptr()) == front);
        let index = if front { n - total } else { 0 };
        choose_one(self, index as i32);
        self.selected[index..index + total].fill(true);
    }
}

/// # Safety
/// Read picture data from the current drawing. Failure leaves the
/// previous clipboard intact, including the pictures that belong to it.
unsafe fn copy_items(e: &mut SheetEditor) -> bool {
    if selected_count0(e) == 0 {
        return false;
    }
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    if !e.copy_rows(store) {
        unsafe {
            warning(e.owner,wide_ptr!("Could not copy the selection. Check for missing pictures or more than 12 MB of pictures."))
        }
        return false;
    }
    true
}

/// # Safety
/// The tab and live plan are on the UI thread. The model borrow ends
/// before any message box runs.
unsafe fn paste_items(e: &mut SheetEditor, hold: bool) {
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    let message = match e.paste_rows(store, hold) {
        Ok(()) => return,
        Err(PasteError::Full) => wide_ptr!("A page can hold up to 2,048 items."),
        Err(PasteError::Pictures) => {
            wide_ptr!("These pictures would exceed the layout limit of 256 pictures or 12 MB.")
        }
    };
    unsafe { warning(e.owner, message) }
}

fn align_items(mut items: PlanEdit<'_>, mut selected: Vec<(i32, Bounds)>, cmd: i32) {
    if selected.len() < 2 {
        return;
    }
    let vertical = cmd == LY_SPREAD_V;
    let axis = |p: V| if vertical { p.y } else { p.x };
    let mut all = Bounds::default();
    let mut size = 0.;
    for &(_, b) in &selected {
        grow(&mut all, b.lo);
        grow(&mut all, b.hi);
        size += axis(b.hi) - axis(b.lo)
    }
    selected.sort_by(|a, b| {
        axis(a.1.lo)
            .partial_cmp(&axis(b.1.lo))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut pos = axis(all.lo);
    let gap = (axis(all.hi) - pos - size) / (selected.len() - 1) as f64;
    for (index, b) in selected {
        let mut d = V::default();
        match cmd {
            LY_LEFT_ALIGN => d.x = all.lo.x - b.lo.x,
            LY_RIGHT_ALIGN => d.x = all.hi.x - b.hi.x,
            LY_TOP_ALIGN => d.y = all.lo.y - b.lo.y,
            LY_BOTTOM_ALIGN => d.y = all.hi.y - b.hi.y,
            LY_CENTER_H => d.x = ((all.lo.x + all.hi.x) - b.lo.x - b.hi.x) * 0.5,
            LY_CENTER_V => d.y = ((all.lo.y + all.hi.y) - b.lo.y - b.hi.y) * 0.5,
            LY_SPREAD_H => {
                d.x = pos - b.lo.x;
                pos += (gap + b.hi.x) - b.lo.x
            }
            LY_SPREAD_V => {
                d.y = pos - b.lo.y;
                pos += (gap + b.hi.y) - b.lo.y
            }
            _ => return,
        }
        let mut item = items.at(index);
        let next = add(item.view().xy(), d);
        item.set_xy(next)
    }
}

/// # Safety
/// Text and schedule bounds use the editor's drawing and measurement
/// context. Finish all measurements before changing the draft.
unsafe fn arrange_items(e: &mut SheetEditor, cmd: i32) {
    if matches!(cmd, LY_FRONT | LY_BACK) {
        e.stack_items(cmd == LY_FRONT);
        return;
    }
    let n = e.items().count() as usize;
    if n > e.selected.len() || selected_count0(e) < 2 {
        return;
    }
    let layout = e.layout.as_mut_ptr();
    let page = page_of(e);
    let rows = items_of(e);
    let mut selected = Vec::new();
    for (index, &on) in e.selected.iter().take(n).enumerate() {
        if on {
            let i = index as i32;
            let bounds = unsafe { sheet_bounds(layout, page, at(rows, i)) };
            if ![bounds.lo.x, bounds.lo.y, bounds.hi.x, bounds.hi.y]
                .into_iter()
                .all(f64::is_finite)
            {
                return;
            }
            selected.push((i, bounds))
        }
    }
    align_items(e.items_edit(), selected, cmd)
}

#[test]
fn sheet_stack_and_spacing_keep_item_identity_and_selection_order() {
    let saved = ACTIVE_SHEET.get();
    let layout = json::Owned::from_bytes(
        br#"{"master":[{"id":"a","x":9},{"id":"b","x":4},{"id":"c","x":0},{"id":"d","x":3}]}"#,
    )
    .unwrap();
    let mut e = SheetEditor::new(layout, SHEETS, -1);
    let bounds = |left: f64| Bounds {
        valid: true,
        lo: v(left, 0.),
        hi: v(left + 1., 1.),
    };
    align_items(
        e.items_edit(),
        vec![(0, bounds(9.)), (3, bounds(3.)), (2, bounds(0.))],
        LY_SPREAD_H,
    );
    assert_eq!(e.items().at(3).xy().x, 4.5);
    e.selected[1] = true;
    e.selected[3] = true;
    e.stack_items(true);
    assert_eq!(&e.selected[..4], &[false, false, true, true]);
    assert_eq!(e.item, 2);
    let ids = |e: &SheetEditor| {
        e.items()
            .children()
            .map(|item| item.id().to_bytes()[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&e), b"acbd");
    e.stack_items(false);
    assert_eq!(ids(&e), b"bdac");
    assert_eq!(&e.selected[..4], &[true, true, false, false]);
    ACTIVE_SHEET.set(saved)
}

#[test]
fn sheet_clipboard_keeps_the_last_good_copy_and_relinks_colliding_pictures() {
    let saved = ACTIVE_SHEET.get();
    let layout=json::Owned::from_bytes(br#"{"master":[{"id":"a","kind":"image","imageId":"one","x":2},{"id":"b","kind":"image","imageId":"missing"}]}"#).unwrap();
    let mut e = SheetEditor::new(layout, SHEETS, -1);
    let mut store = json::Owned::from_bytes(br#"{"one":"ABC"}"#).unwrap();
    choose_one(&mut e, 0);
    assert!(e.copy_rows(store.view()));
    choose_one(&mut e, 1);
    assert!(!e.copy_rows(store.view()));
    assert!(e.clipboard.view().at(0).is(c"id", c"a"));
    store.edit().set_text(c"one", c"XYZ");
    e.paste_rows(store.view(), false).unwrap();
    assert_eq!(e.item, 2);
    assert_eq!(e.item_view().xy().x, 2.25);
    assert!(!e.item_view().is(c"id", c"a"));
    let picture = e.item_view().text(c"imageId");
    assert_ne!(picture, c"one");
    assert!(e.layout.view().field(c"_pictures").is(picture, c"ABC"));
    e.paste_rows(store.view(), true).unwrap();
    assert_eq!(e.item_view().xy().x, 2.);
    assert_eq!(e.layout.view().field(c"_pictures").count(), 1);
    let stamp = e.layout.view().stamp(0);
    e.clip_images.edit().set_text(c"bad", c"");
    assert_eq!(e.paste_rows(store.view(), true), Err(PasteError::Pictures));
    assert_eq!(stamp, e.layout.view().stamp(0));
    assert_eq!(e.item, 3);
    ACTIVE_SHEET.set(saved)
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
            let view = PlanRef::from_raw(layout);
            let seed = PageSeed::capture(view, view.field(c"sheets").at(index - 1), false);
            let mut edit = PlanEdit::from_raw(layout);
            if seed.is_some_and(|seed| seed.insert(&mut edit, index)) {
                edit.field(c"sheets").at(index).as_mut_ptr()
            } else {
                null_mut()
            }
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

/// # Safety
/// This tab has the only editable copy of the sheet. The picker can
/// pump messages. Only add a schedule to the document it started with.
unsafe fn add_table(e: &mut SheetEditor) {
    let Some(choice) = (unsafe { ScheduleChoice::pick(e.owner, false) }) else {
        return;
    };
    if !e.current() {
        return;
    }
    let start = e.layout.view().field(c"sheets").count();
    let count = e.items().count();
    if count >= 2048 {
        unsafe { warning(e.owner, wide_ptr!("A page can hold up to 2,048 items.")) }
        return;
    }
    if e.page < 0 {
        let mut layout = e.layout.edit();
        let mut row = layout.append_entity(c"master", None);
        row.set_text(c"kind", c"schedule");
        choice.apply(row.reborrow());
        row.set_number(c"fontSize", 9.);
        row.set_flag(c"showTitle", true);
        row.set_xy(v(1., 1.));
        if !unsafe { measure_schedule(row, TableSizing::New) } {
            e.items_edit().remove(count);
            unsafe {
                warning(
                    e.owner,
                    wide_ptr!("This schedule is unavailable or too large."),
                )
            }
            return;
        }
        let item = e.items_edit().at(count).as_mut_ptr();
        unsafe { free_position(e.layout.as_mut_ptr(), page_of(e), item) };
    } else if !unsafe { add_sheet_schedule(e.layout.edit(), e.page, &choice.key, choice.sum) } {
        unsafe {
            warning(e.owner,wide_ptr!("The schedule does not fit on these pages. Check the paper size and page count."))
        };
        return;
    } else if e.items().count() == count && e.layout.view().field(c"sheets").count() > start {
        switch_sheet(e, e.page + 1);
    }
    let last = e.items().count() - 1;
    choose_one(e, last);
}

/// # Safety
/// The schedule cache belongs to the active editor thread. Measure a
/// private item and install it only in the original, unchanged tab.
unsafe fn change_table(e: &mut SheetEditor, fit: bool) -> bool {
    let index = e.item;
    let row = e.item_view();
    if !row.is(c"kind", c"schedule") {
        return false;
    }
    let Some(mut draft) = row.duplicate() else {
        return false;
    };
    let sizing = if fit {
        TableSizing::Fit
    } else {
        let Some(choice) = (unsafe { ScheduleChoice::pick(e.owner, row.flag(c"sumSimilar")) })
        else {
            return false;
        };
        choice.apply(draft.edit());
        TableSizing::Contents
    };
    if !e.current() || e.item != index {
        return false;
    }
    if !unsafe { measure_schedule(draft.edit(), sizing) } {
        unsafe {
            warning(
                e.owner,
                wide_ptr!("This schedule is unavailable or too large."),
            )
        };
        return false;
    }
    e.items_edit().exchange(index, draft).is_some()
}

/// # Safety
/// The file dialog and decoder run on the UI thread. Both can call out,
/// so verify the editing session and drawing again before any changes.
unsafe fn picture_action(e: &mut SheetEditor, replace: bool) {
    if replace && !e.item_view().is(c"kind", c"image") {
        return;
    }
    let Some(start) = (unsafe { DocumentMark::capture() }) else {
        return;
    };
    let Some(path) = (unsafe { choose_file(&[], false, "", PICTURE_FILTER) }) else {
        return;
    };
    if !e.current() || !unsafe { start.current() } {
        return;
    }
    let image = {
        let _busy = EditorGuard::enter();
        picture_from_file(&path, 2048, false)
    };
    if !e.current() || !unsafe { start.current() } {
        return;
    }
    let store = unsafe { PlanRef::from_raw(plan()) }.field(c"layoutImages");
    if let Some((image, _)) = image {
        if replace {
            let slot = SheetItem {
                page: e.page,
                index: e.item,
            };
            if slot.replace_image(e.layout.edit(), store, image.view()) {
                return;
            }
        } else if let Some(slot) =
            SheetItem::add_image(e.layout.edit(), e.page, store, image.view(), v(1., 1.))
        {
            choose_one(e, slot.index);
            // SAFETY: measuring other items uses the current schedule cache.
            let space = unsafe {
                PageSpace::measure(e.layout.view(), e.page_view(), e.item_view().as_ptr())
            };
            if e.items().count() > 1 {
                let area = area_of(e.layout.view(), e.page_view());
                if let Some((position, size)) = free_placement(&space, area, e.item_view()) {
                    let mut item = slot.edit(e.layout.edit());
                    item.set_xy(position);
                    set_span(&mut item, size);
                }
            }
            return;
        }
    }
    let message = if replace {
        wide_ptr!(
            "Could not replace the picture. Check the format and the 12 MB layout picture limit."
        )
    } else {
        wide_ptr!(
            "Could not load the picture. Check the format and the 12 MB layout picture limit."
        )
    };
    unsafe { warning(e.owner, message) }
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
LY_NEW=>{
    let mut draft=e.layout.edit();
    if draft.view().field(c"sheets").count()!=0 || draft.view().field(c"master").count()!=0{
        if native_prompt(h,wide_ptr!("Replace this layout with a blank page? Choose No to keep the current pages."),wide_ptr!("New Layout"),3|32|256)!=6 || e.closed.get(){return}
        for key in [c"sheets",c"revisions",c"master"]{draft.replace(key,json::Owned::empty_array())}
    }
    append_page(&mut draft,c"Sheet");
    switch_sheet(e,0);
}
LY_AFTER | LY_BEFORE | LY_COPY=>{
    let sheets=e.layout.view().field(c"sheets");
    let dest=if index<0{if cmd==LY_BEFORE{0}else{sheets.count()}}else{index+i32::from(cmd!=LY_BEFORE)};
    let source=sheets.at(if cmd==LY_BEFORE{dest}else{index});
    let Some(seed)=PageSeed::capture(e.layout.view(),source,cmd==LY_COPY)else{return};
    if !seed.insert(&mut e.layout.edit(),dest){
        warning(h,wide_ptr!("This layout already has 128 pages."));
        return
    }
    switch_sheet(e,dest);
}
LY_DELETE=>{
    if index>=0 && native_prompt(h,wide_ptr!("Remove this page, its items and its page-specific revisions?"),wide_ptr!("Remove Page"),4|256|32)==6 && !e.closed.get() && remove_sheet(&mut e.layout.edit(),index){switch_sheet(e,index)}
}
LY_UP | LY_DOWN=>{
    let to=index+if cmd==LY_UP{-1}else{1};
    if move_sheet(e.layout.edit(),index,to){switch_sheet(e,to)}
}
LY_CHANGE=>{
    let next=page_prompt(e.layout.view(),e.page,true).show(h);
    if next>=0{switch_sheet(e,next-1)}
}
LY_MASTER=>switch_sheet(e,if index>=0{-1}else{0}),
LY_PREV|LY_NEXT=>switch_sheet(e,index+if cmd==LY_PREV{-1}else{1}),
LY_RENUMBER=>{
    if native_prompt(h,wide_ptr!("Renumber all pages in order using the first page prefix? This also resets custom page numbers."),wide_ptr!("Renumber Pages"),4|32|256)==6{
        number_pages(e.layout.edit().field(c"sheets"));
    }
}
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
LY_IMAGE|LY_REPLACE=>picture_action(e,cmd==LY_REPLACE),
LY_TABLE_CONTENT|LY_TABLE_FIT=>{
    if !change_table(e,cmd==LY_TABLE_FIT){return}
}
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
    let draft=if e.layout.view().field(c"sheets").count()!=0{e.layout.view().duplicate()}else{None};
    open_preview(e.owner,draft,e.page);
    return;
},
LY_PRINT | PRINT_PLAN | LY_PDF | LY_SHEET_PDF | PDF_FILE => {
if let Some(draft)=e.layout.view().duplicate(){output_layout(h,draft,index,!matches!(cmd,LY_PRINT|PRINT_PLAN),cmd==LY_SHEET_PDF)}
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
            e.clipboard.view().count() > 0,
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
    e.sheet = fit_rect(
        r,
        frame_of(e.layout.view(), e.page_view()),
        e.zoom,
        e.offset,
    );
    let ok = compose_page(
        dc,
        e.layout.view(),
        e.page_view(),
        e.sheet,
        PlanRef::empty(),
        false,
    );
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
        e.link = Some(window.link());
        measure_controls(e);
        let labels = SheetEditor::tool_labels(PlanRef::from_raw(scene_library().data));
        window.combo(35, labels.iter().map(|s| s.as_slice()), -1);
        let labels = SheetEditor::scale_labels();
        window.combo(24, labels.iter().map(|s| s.as_slice()), -1);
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
            append_page(&mut e.layout.edit(), c"Sheet");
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
            let count = e.layout.view().field(c"sheets").count() as usize + 1;
            let Some(index) = TextList::attach(window, 10).and_then(|pages| pages.selection(count))
            else {
                return 1;
            };
            switch_sheet(e, index as i32 - 1);
        } else {
            let mut selected = [false; 2048];
            let len = selected.len().min(e.items().count() as usize);
            let Some(index) =
                TextList::multiple(window, 11).and_then(|items| items.marks(&mut selected[..len]))
            else {
                return 1;
            };
            e.placing = false;
            e.selected = selected;
            e.item = index;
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
        let Some(i) = window.combo_index(control) else {
            return 1;
        };
        if control == 24 {
            if let Some(scale) = scales
                .get(i as usize)
                .filter(|_| e.item_index(e.item).is_some())
            {
                let index = e.item;
                e.items_edit()
                    .at(index)
                    .set_text(c"scale", scale.name.text());
                remember_sheet(e);
                reload_sheet(e);
            }
        } else if i <= LY_REVISIONS - LY_TEXT + 1 {
            action(e, if i == 0 { LY_SELECT } else { LY_TEXT + i - 1 })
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
        e.snap = window.checked(38);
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
            output_layout(owner, layout, page, true, cmd == LY_SHEET_PDF);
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
    assert_eq!(SheetEditor::scale_labels().len(), 13);
    assert_eq!(
        wide_content(&SheetEditor::scale_labels()[0]),
        wide_content(wide_str!("1/16 in per ft"))
    );
    assert_eq!(
        wide_content(&host.edit(|e| e.page_label(0)).unwrap()),
        wide_content(wide_str!("0   Page Template"))
    );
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
