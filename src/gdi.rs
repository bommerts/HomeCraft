//! Scoped access to native paint messages and memory bitmaps.
//!
//! The handles are deliberately thread-bound (NonNull is neither Send nor
//! Sync). No caller ever owns the window's DC or the displaced GDI object.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::ptr::NonNull;

/// An unlocked, movable HGLOBAL. The host consumes it on either result.
pub(crate) struct ClipboardBlock {
    handle: NonNull<c_void>,
    format: u32,
}

struct LockedBlock<'a>(&'a ClipboardBlock);

impl Drop for LockedBlock<'_> {
    fn drop(&mut self) {
        // SAFETY: acquired exactly once while the block was privately owned.
        unsafe {
            GlobalUnlock(self.0.handle.as_ptr());
        }
    }
}

impl ClipboardBlock {
    fn create(format: u32, size: usize, write: impl FnOnce(&mut [u8])) -> Option<Self> {
        if size == 0 || size > isize::MAX as usize {
            return None;
        }
        // SAFETY: GMEM_MOVEABLE | GMEM_ZEROINIT initializes the whole slice.
        let handle = NonNull::new(unsafe { GlobalAlloc(0x42, size) })?;
        let block = Self { handle, format };
        // SAFETY: the new handle is exclusively owned until into_raw.
        let ptr = NonNull::new(unsafe { GlobalLock(handle.as_ptr()) }.cast::<u8>())?;
        {
            let _lock = LockedBlock(&block);
            // SAFETY: the locked allocation holds size bytes. The closure
            // cannot retain this borrow or access the underlying handle.
            write(unsafe { std::slice::from_raw_parts_mut(ptr.as_ptr(), size) });
        }
        Some(block)
    }

    pub(crate) fn text(s: &std::ffi::CStr) -> Option<Self> {
        // CF_UNICODETEXT. Match MB_ERR_INVALID_CHARS and the 16M-unit limit.
        let text = s.to_str().ok()?;
        let units = text.encode_utf16().take(16 * 1024 * 1024).count();
        if units >= 16 * 1024 * 1024 {
            return None;
        }
        Self::create(13, 2 * (units + 1), |out| {
            for (dst, ch) in out.chunks_exact_mut(2).zip(text.encode_utf16()) {
                dst.copy_from_slice(&ch.to_le_bytes());
            }
        })
    }

    pub(crate) fn dib(width: i32, height: i32, pixels: &[u32]) -> Option<Self> {
        if width <= 0 || height <= 0 || dib_pixels(width, height)? != pixels.len() {
            return None;
        }
        let data = bgra_bytes(pixels);
        let len = u32::try_from(data.len()).ok()?;
        // CF_DIB requires a 40-byte BITMAPINFOHEADER and bottom-up BGRA
        // rows. Write the fields explicitly, without struct padding.
        Self::create(8, 40usize.checked_add(data.len())?, |out| {
            let (header, bits) = out.split_at_mut(40);
            header[0..4].copy_from_slice(&40u32.to_le_bytes());
            header[4..8].copy_from_slice(&width.to_le_bytes());
            header[8..12].copy_from_slice(&height.to_le_bytes());
            header[12..14].copy_from_slice(&1u16.to_le_bytes());
            header[14..16].copy_from_slice(&32u16.to_le_bytes());
            header[20..24].copy_from_slice(&len.to_le_bytes());
            bits.copy_from_slice(data);
        })
    }

    pub(crate) fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).handle.as_ptr()
    }

    /// # Safety
    /// The owner must be a live window on this thread. Its clipboard
    /// callbacks may run before the host returns.
    pub(crate) unsafe fn give_to(self, owner: *mut c_void) -> bool {
        // SAFETY: only unlocked blocks are handed off. The host consumes
        // the allocation on either result, including in regression tests.
        unsafe { native_clipboard(owner, self.format, self.into_raw()) }
    }
}

impl Drop for ClipboardBlock {
    fn drop(&mut self) {
        // SAFETY: into_raw consumes the owner before any transfer.
        unsafe {
            GlobalFree(self.handle.as_ptr());
        }
    }
}

struct ClipboardSession;

impl Drop for ClipboardSession {
    fn drop(&mut self) {
        // SAFETY: the session never leaves the thread that opened it.
        unsafe {
            CloseClipboard();
        }
    }
}

/// # Safety
/// The native host passes an exclusively owned, unlocked, movable block of
/// the given format and a live owner on its window thread. The host gives
/// up ownership regardless of the return value.
pub unsafe fn publish_clipboard(owner: *mut c_void, format: u32, memory: *mut c_void) -> bool {
    let Some(handle) = NonNull::new(memory) else {
        return false;
    };
    let block = ClipboardBlock { handle, format };
    // SAFETY: the caller supplies the window and the clipboard is closed
    // on this thread. No editor borrows span the Windows callbacks.
    if unsafe { OpenClipboard(owner) } == 0 {
        return false;
    }
    let _session = ClipboardSession;
    // SAFETY: SetClipboardData receives a live movable block, unlocked.
    if unsafe { EmptyClipboard() } == 0
        || unsafe { SetClipboardData(format, block.handle.as_ptr()) }.is_null()
    {
        return false;
    }
    block.into_raw();
    true
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    fn inspect(block: &ClipboardBlock, expected: &[u8]) {
        // SAFETY: a test-owned block, never offered to the system clipboard.
        unsafe {
            let handle = block.handle.as_ptr();
            assert!(GlobalSize(handle) >= expected.len());
            let data = NonNull::new(GlobalLock(handle).cast::<u8>()).unwrap();
            let _lock = LockedBlock(block);
            assert_eq!(
                std::slice::from_raw_parts(data.as_ptr(), expected.len()),
                expected
            );
        }
    }

    #[test]
    fn text_has_one_terminator_and_rejects_invalid_input() {
        let data = ClipboardBlock::text(c"A\u{1f3e0}").unwrap();
        assert_eq!(data.format, 13);
        inspect(&data, &[65, 0, 0x3c, 0xd8, 0xe0, 0xdf, 0, 0]);
        inspect(&ClipboardBlock::text(c"").unwrap(), &[0, 0]);
        assert!(ClipboardBlock::text(c"\xff").is_none());
    }

    #[test]
    fn dib_checks_both_dimensions_and_every_channel() {
        let pixels = [0x12345678, 0xff1982ab];
        assert!(ClipboardBlock::dib(2, 2, &pixels).is_none());
        assert!(ClipboardBlock::dib(1, -2, &pixels).is_none());
        let data = ClipboardBlock::dib(1, 2, &pixels).unwrap();
        assert_eq!(data.format, 8);
        let words = [
            40,
            1,
            2,
            (32 << 16) | 1,
            0,
            8,
            0,
            0,
            0,
            0,
            pixels[0],
            pixels[1],
        ];
        inspect(&data, bgra_bytes(&words));
    }
}

pub struct PaintSession {
    dc: NonNull<c_void>,
    owner: Option<(NonNull<c_void>, tagPAINTSTRUCT)>,
}

impl PaintSession {
    /// # Safety
    /// Forward a real WM_PAINT or WM_PRINTCLIENT message on the window's
    /// thread. Finish using this session before returning from that message.
    pub unsafe fn begin(window: *mut c_void, msg: u32, wp: u64) -> Option<Self> {
        let h = NonNull::new(window)?;
        match msg {
            15 => {
                let mut paint = tagPAINTSTRUCT::default();
                // SAFETY: the callback owns this paint request. Keep Windows'
                // output unchanged so Drop can finish this exact request.
                let dc = NonNull::new(unsafe { BeginPaint(window, &mut paint) })?;
                Some(Self {
                    dc,
                    owner: Some((h, paint)),
                })
            }
            792 => Some(Self {
                dc: NonNull::new(wp as *mut c_void)?,
                owner: None,
            }),
            _ => None,
        }
    }

    pub fn dc(&self) -> *mut c_void {
        self.dc.as_ptr()
    }

    pub(crate) fn update_rect(&self) -> Option<tagRECT> {
        self.owner.as_ref().map(|(_, paint)| paint.rcPaint)
    }
}

impl Drop for PaintSession {
    fn drop(&mut self) {
        if let Some((h, paint)) = &mut self.owner {
            // SAFETY: BeginPaint succeeded on this thread. WM_PRINTCLIENT
            // supplies a borrowed DC and never enters this branch.
            unsafe {
                EndPaint(h.as_ptr(), paint);
            }
        }
    }
}

/// Restore the caller's mapping, clipping region and selected objects
/// even when drawing fails partway through a page.
#[must_use]
pub(crate) struct SavedDc {
    handle: NonNull<c_void>,
    level: i32,
}

/// Paint for a closed polygon with no outline.
#[derive(Clone, Copy)]
pub(crate) enum PolygonFill {
    Solid(u32),
    Hatch {
        pattern: i32,
        ink: u32,
        transparent: bool,
    },
}

impl SavedDc {
    /// Consume this saved level so the original brush, pen and background
    /// mode are restored before the local brush is released on every path.
    pub(crate) fn fill_polygon(self, points: &[tagPOINT], fill: PolygonFill) -> bool {
        let Ok(count) = i32::try_from(points.len()) else {
            return false;
        };
        if count < 3 {
            return false;
        }
        let brush = match fill {
            PolygonFill::Solid(ink) => DrawingObject::solid_brush(ink),
            PolygonFill::Hatch { pattern, ink, .. } => DrawingObject::hatch_brush(pattern, ink),
        };
        let Some(brush) = brush else {
            return false;
        };
        let state = self;
        let dc = state.dc();
        // SAFETY: this saved level owns both selections. NULL_PEN is a
        // stock object. Polygon reads only the initialized points above.
        let ok = unsafe {
            !SelectObject(dc, brush.raw()).is_null()
                && !SelectObject(dc, GetStockObject(8)).is_null()
                && (!matches!(
                    fill,
                    PolygonFill::Hatch {
                        transparent: true,
                        ..
                    }
                ) || SetBkMode(dc, 1) != 0)
                && Polygon(dc, points.as_ptr(), count) != 0
        };
        state.restore() && ok
    }
}

#[test]
fn polygon_fills_restore_the_pen_brush_and_background_for_the_next_layer() {
    let surface = MemorySurface::dib(24, -24).unwrap();
    let dc = surface.dc();
    let triangle = [
        tagPOINT { x: 1, y: 1 },
        tagPOINT { x: 22, y: 1 },
        tagPOINT { x: 1, y: 22 },
    ];
    // SAFETY: the test owns the DC until all nested drawing levels end.
    unsafe {
        let pen = GetStockObject(7);
        let brush = GetStockObject(0);
        let previous_pen = SelectObject(dc, pen);
        let previous_brush = SelectObject(dc, brush);
        let previous_mode = SetBkMode(dc, 2);
        for fill in [
            PolygonFill::Solid(0x40c080),
            PolygonFill::Hatch {
                pattern: 2,
                ink: 0x123456,
                transparent: false,
            },
            PolygonFill::Hatch {
                pattern: 3,
                ink: 0x123456,
                transparent: true,
            },
        ] {
            for count in 0..=3 {
                let mut state = SavedDc::save(dc).unwrap();
                state.transparent();
                assert_eq!(state.fill_polygon(&triangle[..count], fill), count == 3);
                assert_eq!(SetBkMode(dc, 2), 2);
                assert_eq!(SelectObject(dc, brush), brush);
                assert_eq!(SelectObject(dc, pen), pen);
            }
        }
        SetBkMode(dc, previous_mode);
        SelectObject(dc, previous_brush);
        SelectObject(dc, previous_pen);
    }
}

impl SavedDc {
    pub(crate) fn restore(self) -> bool {
        let dc = std::mem::ManuallyDrop::new(self);
        // SAFETY: consume the saved level exactly once and report failure.
        unsafe { RestoreDC(dc.handle.as_ptr(), dc.level) != 0 }
    }

    /// # Safety
    /// Keep this DC alive on its drawing thread, and balance any other
    /// save/restore calls inside this scope before dropping the guard.
    pub(crate) unsafe fn save(dc: *mut c_void) -> Option<Self> {
        let handle = NonNull::new(dc)?;
        // SAFETY: the caller lends a live DC to this guard.
        let level = unsafe { SaveDC(dc) };
        if level == 0 {
            return None;
        }
        Some(Self { handle, level })
    }
}

impl Drop for SavedDc {
    fn drop(&mut self) {
        // SAFETY: this is the same thread and the same saved DC level.
        unsafe {
            RestoreDC(self.handle.as_ptr(), self.level);
        }
    }
}

/// A GDI object created on this thread, never a borrowed stock object.
/// Drop any DC selections before releasing their owners.
pub(crate) struct DrawingObject(NonNull<c_void>);

impl DrawingObject {
    pub(crate) fn from_logfont(mut font: tagLOGFONTW) -> Option<Self> {
        *font.lfFaceName.last_mut()? = 0;
        // SAFETY: the face name is terminated and GDI copies this complete
        // descriptor. A successful call transfers ownership of a new font.
        NonNull::new(unsafe { CreateFontIndirectW(&mut font) }).map(Self)
    }

    pub(crate) fn ui_font(
        height: i32,
        weight: i32,
        italic: bool,
        underline: bool,
        quality: u32,
    ) -> Option<Self> {
        Self::rotated_font(height, 0, weight, italic, underline, quality)
    }

    fn rotated_font(
        height: i32,
        rotation: i32,
        weight: i32,
        italic: bool,
        underline: bool,
        quality: u32,
    ) -> Option<Self> {
        // SAFETY: the face name is static and the other arguments are scalar.
        NonNull::new(unsafe {
            CreateFontW(
                height,
                0,
                rotation,
                rotation,
                weight,
                u32::from(italic),
                u32::from(underline),
                0,
                1,
                0,
                0,
                quality,
                0,
                wide_ptr!("Segoe UI"),
            )
        })
        .map(Self)
    }

    pub(crate) fn hatch_brush(pattern: i32, color: u32) -> Option<Self> {
        // SAFETY: only scalar inputs. A successful call transfers ownership.
        NonNull::new(unsafe { CreateHatchBrush(pattern, color) }).map(Self)
    }

    pub(crate) fn solid_brush(color: u32) -> Option<Self> {
        // SAFETY: CreateSolidBrush returns null or a new caller-owned brush.
        NonNull::new(unsafe { CreateSolidBrush(color) }).map(Self)
    }

    pub(crate) fn solid_pen(width: i32, color: u32) -> Option<Self> {
        // SAFETY: CreatePen returns either null or a new caller-owned pen.
        NonNull::new(unsafe { CreatePen(0, width, color) }).map(Self)
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// Segoe UI at the requested height and rotation in tenths of a degree.
/// The object stays on the thread where it was created.
pub(crate) struct UiFont(DrawingObject);

impl UiFont {
    pub(crate) fn from_logfont(font: tagLOGFONTW) -> Option<Self> {
        DrawingObject::from_logfont(font).map(Self)
    }

    pub(crate) fn new(
        height: i32,
        rotation: i32,
        weight: i32,
        italic: bool,
        underline: bool,
        quality: u32,
    ) -> Option<Self> {
        DrawingObject::rotated_font(height, rotation, weight, italic, underline, quality).map(Self)
    }

    /// # Safety
    /// Keep the caller's DC live on this thread and all selections nested
    /// until the run ends. No external restore may pop the saved DC level.
    pub(crate) unsafe fn select(&self, dc: *mut c_void) -> Option<TextRun<'_>> {
        // SAFETY: the caller lends the DC for the run. The guard restores
        // its previous font and text settings, including on early return.
        let saved = unsafe { SavedDc::save(dc)? };
        let previous = unsafe { SelectObject(dc, self.0.raw()) };
        if previous.is_null() || previous as isize == -1 {
            return None;
        }
        Some(TextRun { saved, _font: self })
    }
}

/// A selected font, with text lengths always taken from the borrowed slices.
pub(crate) struct TextRun<'a> {
    saved: SavedDc,
    _font: &'a UiFont,
}
/// Rounded GDI widths can overflow a column at small scales. Compute the
/// new advances from cumulative positions to keep the last character visible.
fn fit_advances(width: i32, extent: i32, steps: &mut [i32]) -> bool {
    if width <= 0 || extent <= width {
        return false;
    }
    let mut last = 0;
    for step in steps {
        let next = round(f64::from(*step) * f64::from(width) / f64::from(extent)) as i32;
        let Some(delta) = next.checked_sub(last) else {
            return false;
        };
        *step = delta;
        last = next;
    }
    true
}

/// # Safety
/// The caller lends a live DC with the desired font selected. GDI reads
/// exactly the provided units, with no flags that modify the source text.
pub(crate) unsafe fn fitted_paper_line(dc: *mut c_void, mut r: tagRECT, units: &[u16], align: i32) {
    let Some(width) = r.right.checked_sub(r.left).filter(|w| *w > 0) else {
        return;
    };
    let Ok(n) = i32::try_from(units.len()) else {
        return;
    };
    if n == 0 || r.top >= r.bottom || dc.is_null() {
        return;
    }
    let mut dx = [0i32; 4096];
    let mut extent = tagSIZE::default();
    let source = units.as_ptr().cast_mut();
    if let Some(steps) = dx.get_mut(..units.len()) {
        // SAFETY: steps has one writable entry for each UTF-16 unit.
        let ok = unsafe {
            GetTextExtentExPointW(
                dc,
                source,
                n,
                i32::MAX,
                null_mut(),
                steps.as_mut_ptr(),
                &mut extent,
            )
        };
        if ok != 0 && fit_advances(width, extent.cx, steps) {
            let y = (i64::from(r.top) + i64::from(r.bottom) - i64::from(extent.cy)) / 2;
            let Ok(y) = i32::try_from(y) else { return };
            // SAFETY: both arrays have length n, and the rectangle lives
            // for the complete clipped draw.
            unsafe {
                ExtTextOutW(
                    dc,
                    r.left,
                    y,
                    4,
                    &mut r,
                    source,
                    n as u32,
                    steps.as_mut_ptr(),
                )
            };
            return;
        }
    }
    // SAFETY: only left, center and right are permitted alignment values.
    // No terminating null character is needed for this counted input.
    unsafe {
        DrawTextW(
            dc,
            source,
            n,
            &mut r,
            32 | 4 | 2048 | align.clamp(0, 2) as u32,
        )
    };
}

impl SavedDc {
    pub(crate) fn font<'a>(&'a mut self, font: &'a UiFont) -> Option<TextRun<'a>> {
        // SAFETY: the saved level and the selected font both outlive the run.
        unsafe { font.select(self.dc()) }
    }
}

impl TextRun<'_> {
    pub(crate) fn divider(&mut self, x: i32, top: i32, bottom: i32, ink: u32) {
        self.saved
            .line(tagPOINT { x, y: top }, tagPOINT { x, y: bottom }, ink);
    }

    pub(crate) fn align_left(&mut self) {
        // SAFETY: the current text selection restores alignment on drop.
        unsafe { SetTextAlign(self.saved.dc(), 0) };
    }
    pub(crate) fn fitted(&self, bounds: tagRECT, text: &[u16], align: i32) {
        // SAFETY: the selected font and DC are borrowed through this call.
        unsafe { fitted_paper_line(self.saved.dc(), bounds, text, align) }
    }
    pub(crate) fn centered_or_wrapped(&self, mut rect: tagRECT, text: &[u16], wrap: bool) {
        let Ok(n) = i32::try_from(text.len()) else {
            return;
        };
        if n == 0 {
            return;
        }
        let style = if wrap {
            2048 | 16 | 1
        } else {
            32 | 1 | 4 | 2048
        };
        // SAFETY: both styles are read only and use a counted UTF-16 slice.
        unsafe {
            DrawTextW(
                self.saved.dc(),
                text.as_ptr().cast_mut(),
                n,
                &mut rect,
                style,
            )
        };
    }
}

#[test]
fn fitted_character_widths_round_cumulative_positions_without_drift() {
    let mut widths = [1, 3, 4, 6, 7];
    assert!(fit_advances(4, 7, &mut widths));
    assert_eq!(widths, [1, 1, 0, 1, 1]);
    assert!(!fit_advances(7, 7, &mut widths));
    assert!(!fit_advances(0, 7, &mut widths));
    assert!(!fit_advances(2, 3, &mut [i32::MIN, i32::MAX]));
}

impl TextRun<'_> {
    pub(crate) fn style(&mut self, ink: u32, align: u32, fill: Option<u32>) {
        let dc = self.saved.handle.as_ptr();
        // SAFETY: these scalar settings are scoped to this saved DC.
        unsafe {
            SetTextColor(dc, ink);
            SetTextAlign(dc, align);
            if let Some(fill) = fill {
                SetBkMode(dc, 2);
                SetBkColor(dc, fill);
            }
        }
    }

    pub(crate) fn measure(&self, text: &[u16]) -> Option<tagSIZE> {
        self.saved.measure_label(text)
    }

    pub(crate) fn line_label(&mut self, mut bounds: tagRECT, ink: u32, text: &[u16]) -> bool {
        let Ok(count) = i32::try_from(text.len()) else {
            return false;
        };
        let dc = self.saved.handle.as_ptr();
        // SAFETY: a single left-aligned line with ellipsis. No string
        // modification flag is set. The saved DC scopes both settings.
        unsafe {
            SetBkMode(dc, 1);
            SetTextColor(dc, ink);
            DrawTextW(
                dc,
                text.as_ptr().cast_mut(),
                count,
                &mut bounds,
                4 | 32 | 2048 | 32768,
            ) > 0
        }
    }

    pub(crate) fn clipped(&self, at: tagPOINT, mut clip: tagRECT, text: &[u16]) -> bool {
        let Ok(n) = u32::try_from(text.len()) else {
            return false;
        };
        // SAFETY: ETO_CLIPPED reads only this local rectangle, the
        // supplied UTF-16 run and the font selected by this guard.
        unsafe {
            ExtTextOutW(
                self.saved.dc(),
                at.x,
                at.y,
                4,
                &mut clip,
                text.as_ptr().cast_mut(),
                n,
                null_mut(),
            ) != 0
        }
    }

    pub(crate) fn opaque(&self, at: tagPOINT, mut background: tagRECT, text: &[u16]) -> bool {
        let Ok(count) = u32::try_from(text.len()) else {
            return false;
        };
        // SAFETY: ETO_OPAQUE reads the local rectangle. No spacing
        // array is supplied and the count is in UTF-16 code units.
        unsafe {
            ExtTextOutW(
                self.saved.handle.as_ptr(),
                at.x,
                at.y,
                2,
                &mut background,
                text.as_ptr().cast_mut(),
                count,
                null_mut(),
            ) != 0
        }
    }

    pub(crate) fn draw(&self, at: tagPOINT, text: &[u16]) -> bool {
        let Ok(n) = i32::try_from(text.len()) else {
            return false;
        };
        // SAFETY: TextOutW reads only the provided count and borrows the
        // slice synchronously. It does not require a trailing terminator.
        unsafe {
            TextOutW(
                self.saved.handle.as_ptr(),
                at.x,
                at.y,
                text.as_ptr().cast_mut(),
                n,
            ) != 0
        }
    }
}

#[test]
fn nested_text_restores_the_callers_font_alignment_and_colors() {
    let surface = MemorySurface::dib(160, -64).unwrap();
    let dc = surface.dc();
    let a = UiFont::new(-14, 0, 400, false, false, 5).unwrap();
    let b = UiFont::new(-18, 90, 700, true, true, 4).unwrap();
    let text: Vec<u16> = "Area 26 m²".encode_utf16().collect();
    // SAFETY: the surface and both fonts outlive all nested selections.
    unsafe {
        let old = SelectObject(dc, GetStockObject(13));
        let old_mode = SetBkMode(dc, 1);
        let old_align = SetTextAlign(dc, 2);
        let old_ink = SetTextColor(dc, 0xa100);
        let old_bg = SetBkColor(dc, 0x122334);
        assert!(a.select(null_mut()).is_none());
        {
            let mut run = a.select(dc).unwrap();
            run.style(0xf0, 6, Some(0xfefefe));
            let extent = run.measure(&text).unwrap();
            assert!(extent.cx > run.measure(&text[..1]).unwrap().cx);
            {
                let mut inner = b.select(dc).unwrap();
                inner.style(0, 0, None);
                assert!(inner.draw(tagPOINT { x: 4, y: 10 }, &text));
            }
            assert_eq!(run.measure(&text).unwrap().cx, extent.cx);
            assert_eq!(SetTextAlign(dc, 6), 6);
            assert_eq!(SetTextColor(dc, 0xf0), 0xf0);
            assert_eq!(SetBkColor(dc, 0xfefefe), 0xfefefe);
            assert!(run.draw(tagPOINT { x: 60, y: 28 }, &text));
        }
        assert_eq!(SetBkMode(dc, old_mode), 1);
        assert_eq!(SetTextAlign(dc, old_align), 2);
        assert_eq!(SetTextColor(dc, old_ink), 0xa100);
        assert_eq!(SetBkColor(dc, old_bg), 0x122334);
        assert_eq!(SelectObject(dc, old), GetStockObject(13));
    }
}

/// Owned pen. Unlike a stock handle this must be deleted after deselection.
pub(crate) struct Pen(DrawingObject);

impl Pen {
    fn simple(style: i32, width: i32, ink: u32) -> Option<Self> {
        // SAFETY: this call only consumes scalars and creates a new pen.
        NonNull::new(unsafe { CreatePen(style, width, ink) }).map(|pen| Self(DrawingObject(pen)))
    }

    pub(crate) fn solid(width: i32, ink: u32) -> Option<Self> {
        DrawingObject::solid_pen(width, ink).map(Self)
    }

    pub(crate) fn dash_dot(ink: u32) -> Option<Self> {
        Self::simple(3, 1, ink)
    }

    pub(crate) fn dashed(dotted: bool, ink: u32) -> Option<Self> {
        Self::simple(if dotted { 2 } else { 1 }, 1, ink)
    }

    pub(crate) fn invisible(width: i32) -> Option<Self> {
        Self::simple(5, width, u32::MAX)
    }

    pub(crate) fn pattern(width: i32, ink: u32, lengths: &[u32]) -> Option<Self> {
        let width = u32::try_from(width).ok()?;
        let count = u32::try_from(lengths.len()).ok()?;
        if lengths.is_empty() || lengths.len() > 16 {
            return None;
        }
        let brush = tagLOGBRUSH {
            lbStyle: 0,
            lbColor: ink,
            lbHatch: 0,
        };
        // SAFETY: geometric user style, flat end caps. GDI copies both
        // the brush description and the checked number of pattern entries.
        let raw =
            unsafe { ExtCreatePen(0x10000 | 7 | 0x200, width, &brush, count, lengths.as_ptr()) };
        NonNull::new(raw).map(|pen| Self(DrawingObject(pen)))
    }

    /// # Safety
    /// The DC must be live on this thread until this guard is dropped.
    /// Keep selections and SaveDC levels nested in reverse drop order.
    pub(crate) unsafe fn select(&self, dc: *mut c_void) -> Option<Stroke<'_>> {
        let dc = NonNull::new(dc)?;
        // SAFETY: this owned pen and the caller's DC outlive the guard.
        let previous = NonNull::new(unsafe { SelectObject(dc.as_ptr(), self.0.raw()) })?;
        Some(Stroke {
            dc,
            previous,
            background: None,
            _pen: self,
        })
    }
}

/// Drawing methods expose only slices, never independent pointers and counts.
/// The pen stays alive until the displaced handle has been put back.
pub(crate) struct Stroke<'a> {
    dc: NonNull<c_void>,
    previous: NonNull<c_void>,
    background: Option<i32>,
    _pen: &'a Pen,
}

impl Stroke<'_> {
    pub(crate) fn transparent(&mut self) {
        if self.background.is_none() {
            // SAFETY: the DC remains live for this stroke. Zero means failure.
            let mode = unsafe { SetBkMode(self.dc.as_ptr(), 1) };
            self.background = (mode != 0).then_some(mode);
        }
    }

    pub(crate) fn segment(&self, start: tagPOINT, end: tagPOINT) -> bool {
        // SAFETY: the selected pen and DC both outlive this stroke. Use
        // the original GDI primitives so metafiles keep identical paths.
        let dc = self.dc.as_ptr();
        unsafe { MoveToEx(dc, start.x, start.y, null_mut()) != 0 && LineTo(dc, end.x, end.y) != 0 }
    }

    pub(crate) fn line(&self, points: &[tagPOINT]) -> bool {
        let Ok(n) = i32::try_from(points.len()) else {
            return false;
        };
        // SAFETY: the DC is live and the points are borrowed for the call.
        n >= 2 && unsafe { Polyline(self.dc.as_ptr(), points.as_ptr(), n) != 0 }
    }

    pub(crate) fn segments(&self, segments: &[[tagPOINT; 2]]) -> bool {
        let lengths = [2u32; 256];
        segments.chunks(lengths.len()).all(|chunk| {
            // SAFETY: the flattened slice has two points for each count.
            unsafe {
                PolyPolyline(
                    self.dc.as_ptr(),
                    chunk.as_flattened().as_ptr(),
                    lengths.as_ptr(),
                    chunk.len() as u32,
                ) != 0
            }
        })
    }

    fn with_brush(&self, fill: Option<u32>, draw: impl FnOnce(*mut c_void) -> bool) -> bool {
        let brush = fill.and_then(DrawingObject::solid_brush);
        let dc = self.dc.as_ptr();
        // SAFETY: stock NULL_BRUSH is borrowed. The local brush, if any,
        // stays owned until the prior brush is restored.
        let handle = brush
            .as_ref()
            .map_or_else(|| unsafe { GetStockObject(5) }, DrawingObject::raw);
        let Some(previous) = NonNull::new(unsafe { SelectObject(dc, handle) }) else {
            return false;
        };
        let ok = draw(dc);
        // SAFETY: no other brush changes occur inside these GDI calls.
        unsafe { SelectObject(dc, previous.as_ptr()) };
        ok
    }

    pub(crate) fn polygon(&self, points: &[tagPOINT], fill: Option<u32>) -> bool {
        let Ok(n) = i32::try_from(points.len()) else {
            return false;
        };
        n >= 2
            && self.with_brush(fill, |dc| {
                // SAFETY: the complete point slice stays live during Polygon.
                unsafe { Polygon(dc, points.as_ptr(), n) != 0 }
            })
    }

    pub(crate) fn bezier(&self, points: &[tagPOINT; 4]) -> bool {
        // SAFETY: one complete cubic segment with three control/end points
        // following its initial point. GDI retains no pointer.
        unsafe { PolyBezier(self.dc.as_ptr(), points.as_ptr().cast_mut(), 4) != 0 }
    }

    pub(crate) fn rectangle(&self, r: tagRECT, fill: Option<u32>) -> bool {
        self.with_brush(fill, |dc| {
            // SAFETY: only scalar bounds on the live drawing DC.
            unsafe { Rectangle(dc, r.left, r.top, r.right, r.bottom) != 0 }
        })
    }

    pub(crate) fn ellipses(&self, bounds: &[tagRECT], fill: u32) -> bool {
        self.with_brush(Some(fill), |dc| {
            // SAFETY: each call consumes only the coordinates of the
            // current rectangle, with one live brush for the whole group.
            bounds
                .iter()
                .all(|r| unsafe { Ellipse(dc, r.left, r.top, r.right, r.bottom) != 0 })
        })
    }

    pub(crate) fn ellipse(&self, a: tagPOINT, b: tagPOINT, fill: Option<u32>) -> bool {
        self.with_brush(fill, |dc| {
            // SAFETY: only scalar bounds and the currently selected DC.
            unsafe { Ellipse(dc, a.x, a.y, b.x, b.y) != 0 }
        })
    }
}

impl Drop for Stroke<'_> {
    fn drop(&mut self) {
        // SAFETY: restore the caller's live DC before releasing the pen borrow.
        unsafe {
            if let Some(mode) = self.background {
                SetBkMode(self.dc.as_ptr(), mode);
            }
            SelectObject(self.dc.as_ptr(), self.previous.as_ptr());
        }
    }
}

#[test]
fn scoped_pen_restores_the_callers_pen_brush_and_background() {
    let surface = MemorySurface::dib(20, -20).unwrap();
    let dc = surface.dc();
    let points = [
        tagPOINT { x: 1, y: 1 },
        tagPOINT { x: 15, y: 1 },
        tagPOINT { x: 2, y: 14 },
    ];
    // SAFETY: all selections are nested on this thread and end before the
    // backing bitmap and memory DC go out of scope.
    unsafe {
        let old_pen = SelectObject(dc, GetStockObject(7));
        let old_brush = SelectObject(dc, GetStockObject(0));
        let old_background = SetBkMode(dc, 2);
        assert!(Pen::pattern(1, 0, &[]).is_none());
        assert!(Pen::pattern(1, 0, &[3; 17]).is_none());
        let pen = Pen::pattern(1, 0x00ff00, &[4, 2]).unwrap();
        assert!(pen.select(null_mut()).is_none());
        {
            let mut stroke = pen.select(dc).unwrap();
            stroke.transparent();
            stroke.transparent();
            assert!(!stroke.line(&points[..1]));
            assert!(!stroke.polygon(&[], None));
            assert!(stroke.line(&points));
            assert!(stroke.segments(&[[points[0], points[1]]; 257]));
            assert!(stroke.polygon(&points, Some(0xff00ff)));
            assert!(stroke.ellipse(points[0], tagPOINT { x: 16, y: 16 }, None));
        }
        assert_eq!(SetBkMode(dc, old_background), 2);
        assert_eq!(SelectObject(dc, old_brush), GetStockObject(0));
        assert_eq!(SelectObject(dc, old_pen), GetStockObject(7));
    }
}

impl Drop for DrawingObject {
    fn drop(&mut self) {
        // SAFETY: each constructor takes unique ownership of a new handle.
        unsafe {
            DeleteObject(self.raw());
        }
    }
}

/// A thread-bound client DC must go back to its original window, even when
/// another message changes which window the editor considers active.
pub(crate) struct ClientDc {
    window: NonNull<c_void>,
    dc: NonNull<c_void>,
}

impl ClientDc {
    /// # Safety
    /// The window must belong to this thread and outlive the returned guard.
    pub(crate) unsafe fn acquire(window: *mut c_void) -> Option<Self> {
        let window = NonNull::new(window)?;
        // SAFETY: the caller supplies a live client window.
        let dc = NonNull::new(unsafe { GetDC(window.as_ptr()) })?;
        Some(Self { window, dc })
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.dc.as_ptr()
    }
}

impl Drop for ClientDc {
    fn drop(&mut self) {
        // SAFETY: only this guard releases the matching window/DC pair.
        unsafe { ReleaseDC(self.window.as_ptr(), self.dc.as_ptr()) };
    }
}

pub(crate) struct MemoryDc(NonNull<c_void>);

/// Collect a single text outline in a private DC. Windows can leave a
/// partially recorded path on failure. End that path before restoring
/// the previous font and releasing the temporary one.
struct GlyphPath<'a>(&'a mut MemoryDc);

impl Drop for GlyphPath<'_> {
    fn drop(&mut self) {
        // SAFETY: the path was started on this DC and has no other user.
        unsafe {
            AbortPath(self.0.raw());
        }
    }
}

impl MemoryDc {
    pub(crate) fn glyph_outline(
        &mut self,
        font: tagLOGFONTW,
        label: &[u16],
    ) -> Option<Vec<(tagPOINT, u8)>> {
        let length = i32::try_from(label.len()).ok()?;
        if length == 0 || length > 31 || !font.lfFaceName.contains(&0) {
            return None;
        }
        let font = DrawingObject::from_logfont(font)?;
        let dc = self.raw();
        // SAFETY: the private DC and font outlive this saved selection.
        let _restore = unsafe { SavedDc::save(dc) }?;
        if unsafe { SelectObject(dc, font.raw()) }.is_null()
            || unsafe { SetTextAlign(dc, 6 | 24) } == u32::MAX
            || unsafe { SetBkMode(dc, 1) } == 0
            || unsafe { BeginPath(dc) } == 0
        {
            return None;
        }
        let _abort = GlyphPath(self);
        // SAFETY: GDI reads only this short, initialized UTF-16 slice.
        if unsafe { TextOutW(dc, 0, 0, label.as_ptr().cast_mut(), length) } == 0
            || unsafe { EndPath(dc) } == 0
        {
            return None;
        }
        // SAFETY: with zero capacity GetPath only reports the point count.
        let count = unsafe { GetPath(dc, null_mut(), null_mut(), 0) };
        if !(1..=4096).contains(&count) {
            return None;
        }
        let mut positions = vec![tagPOINT::default(); count as usize];
        let mut kinds = vec![0u8; positions.len()];
        // SAFETY: both arrays are sized for the exact same positive count.
        let loaded = unsafe { GetPath(dc, positions.as_mut_ptr(), kinds.as_mut_ptr(), count) };
        (loaded == count).then(|| positions.into_iter().zip(kinds).collect())
    }
}

impl MemoryDc {
    pub(crate) fn screen() -> Option<Self> {
        // SAFETY: null asks for a display-compatible memory DC.
        unsafe { Self::create(null_mut()) }
    }

    unsafe fn create(reference: *mut c_void) -> Option<Self> {
        // SAFETY: the caller supplies a live DC or null for the screen.
        NonNull::new(unsafe { CreateCompatibleDC(reference) }).map(Self)
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: this is a uniquely owned, thread-local memory DC.
        unsafe {
            DeleteDC(self.raw());
        }
    }
}

/// A 32-bit image list borrowed by controls that do not destroy it.
/// The non-null handle keeps the owner on its creating thread. Active
/// callbacks keep their own owner while another message replaces a list.
pub(crate) struct ControlImages(NonNull<c_void>);

#[derive(Copy, Clone)]
pub(crate) enum ImageStyle {
    Normal = 0,
    Transparent = 1,
    Dimmed = 4,
}

impl ControlImages {
    pub(crate) fn new(side: i32, capacity: i32, grow: i32) -> Option<Self> {
        if !(1..=112).contains(&side)
            || !(0..=4096).contains(&capacity)
            || !(1..=4096).contains(&grow)
        {
            return None;
        }
        // SAFETY: supported dimensions, independent 32-bit image storage.
        NonNull::new(unsafe { ImageList_Create(side, side, 32, capacity, grow) }).map(Self)
    }
    pub(crate) fn slots(side: i32, count: i32) -> Option<Self> {
        let list = Self::new(side, count, 1)?;
        // SAFETY: the new list has no consumers yet.
        (unsafe { ImageList_SetImageCount(list.handle(), count as u32) } != 0).then_some(list)
    }
    pub(crate) fn handle(&self) -> *mut c_void {
        self.0.as_ptr()
    }
    pub(crate) fn len(&self) -> Option<usize> {
        // SAFETY: this owner outlives the query.
        usize::try_from(unsafe { ImageList_GetImageCount(self.handle()) }).ok()
    }
    pub(crate) fn clear(&self) {
        // SAFETY: -1 clears the contents and retains the list.
        unsafe { ImageList_Remove(self.handle(), -1) };
    }
    pub(crate) fn add(&self, bitmap: &OwnedBitmap) -> Option<usize> {
        // SAFETY: the list copies the deselected bitmap before returning.
        usize::try_from(unsafe { ImageList_Add(self.handle(), bitmap.handle(), null_mut()) }).ok()
    }
    pub(crate) fn replace(&self, slot: usize, bitmap: &OwnedBitmap) -> bool {
        if self.len().is_none_or(|n| slot >= n) {
            return false;
        }
        // SAFETY: the native count fits an i32. The bitmap is live and
        // the index was checked against this exact list.
        unsafe { ImageList_Replace(self.handle(), slot as i32, bitmap.handle(), null_mut()) != 0 }
    }
    pub(crate) fn draw(
        &self,
        canvas: &mut SavedDc,
        index: i32,
        at: tagPOINT,
        style: ImageStyle,
    ) -> bool {
        if index < 0 || self.len().is_none_or(|n| index as usize >= n) {
            return false;
        }
        // SAFETY: both owners remain live through this draw. The native
        // styles select normal, transparent or dimmed rendering.
        unsafe { ImageList_Draw(self.handle(), index, canvas.dc(), at.x, at.y, style as u32) != 0 }
    }
}
impl Drop for ControlImages {
    fn drop(&mut self) {
        // SAFETY: the last owner releases the independent native list.
        unsafe { ImageList_Destroy(self.handle()) };
    }
}

pub(crate) struct OwnedBitmap {
    handle: NonNull<c_void>,
    mapping: Option<(NonNull<u32>, usize)>,
}

impl OwnedBitmap {
    pub(crate) fn handle(&self) -> *mut c_void {
        self.handle.as_ptr()
    }

    pub(crate) fn into_raw(self) -> (*mut c_void, *mut u8) {
        let bits = self.mapping.map_or(null_mut(), |(p, _)| p.as_ptr().cast());
        let handle = self.handle();
        std::mem::forget(self);
        (handle, bits)
    }

    /// # Safety
    /// Finish all GL writes first. Do not let native code access the bitmap
    /// or select it for drawing while the returned borrow is live.
    pub(crate) unsafe fn pixels_mut(&mut self) -> Option<&mut [u32]> {
        let (ptr, count) = self.mapping?;
        // SAFETY: synchronize pending writes by GDI on this thread before
        // exposing the initialized, four-byte aligned DIB to Rust.
        if unsafe { GdiFlush() } == 0 {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts_mut(ptr.as_ptr(), count) })
    }
}

/// Select a cached bitmap only for the duration of a blit. A DC per cache
/// entry would double the number of persistent GDI handles.
pub(crate) struct BitmapSource<'a> {
    dc: MemoryDc,
    previous: NonNull<c_void>,
    _bitmap: &'a OwnedBitmap,
}

impl OwnedBitmap {
    pub(crate) fn source(&self) -> Option<BitmapSource<'_>> {
        // SAFETY: the DC belongs to this thread. The bitmap is borrowed
        // through de-selection. GDI rejects a bitmap already in another DC.
        let dc = unsafe { MemoryDc::create(null_mut()) }?;
        let previous = NonNull::new(unsafe { SelectObject(dc.raw(), self.handle()) })?;
        if previous.as_ptr() as isize == -1 {
            return None;
        }
        Some(BitmapSource {
            dc,
            previous,
            _bitmap: self,
        })
    }
}

impl BitmapSource<'_> {
    pub(crate) fn dc(&self) -> *mut c_void {
        self.dc.raw()
    }
}

impl Drop for BitmapSource<'_> {
    fn drop(&mut self) {
        // SAFETY: this restores the object returned by the successful selection.
        unsafe {
            SelectObject(self.dc.raw(), self.previous.as_ptr());
        }
    }
}

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: the selecting DC is always released before its bitmap.
        unsafe {
            DeleteObject(self.handle());
        }
    }
}

pub struct MemorySurface {
    // Drop order matters even if restoring the previous object fails.
    dc: MemoryDc,
    bitmap: Option<OwnedBitmap>,
    previous: NonNull<c_void>,
}

fn dib_pixels(width: i32, height: i32) -> Option<usize> {
    let width = usize::try_from(width).ok()?;
    let rows = usize::try_from(height.checked_abs()?).ok()?;
    if width == 0 || rows == 0 {
        return None;
    }
    let len = width.checked_mul(rows)?;
    // GDI uses a DWORD byte count. A Rust slice must also fit in isize.
    (len <= (u32::MAX as usize).min(isize::MAX as usize) / size_of::<u32>()).then_some(len)
}

/// An uncompressed, tightly packed BGRA image. Its row order is part
/// of the description. The slice must contain the entire declared grid.
pub(crate) struct Dib32<'a> {
    width: i32,
    height: i32,
    pixels: &'a [u32],
}

impl<'a> Dib32<'a> {
    pub(crate) fn bottom_up(width: i32, height: i32, pixels: &'a [u32]) -> Option<Self> {
        if height <= 0 || dib_pixels(width, height)? != pixels.len() {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    pub(crate) fn top_down(width: i32, height: i32, pixels: &'a [u32]) -> Option<Self> {
        let mut image = Self::bottom_up(width, height, pixels)?;
        image.height = -height;
        Some(image)
    }

    fn info(&self) -> tagBITMAPINFO {
        tagBITMAPINFO {
            bmiHeader: tagBITMAPINFOHEADER {
                biSize: size_of::<tagBITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: self.height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// # Safety
    /// The destination is a live DC on this thread, independent of the
    /// source. GDI copies the complete grid before the borrow ends.
    pub(crate) unsafe fn copy_to(&self, dc: *mut c_void, at: tagPOINT) -> bool {
        let rows = self.height.unsigned_abs();
        // SAFETY: the checked image supplies every row in the header.
        unsafe {
            SetDIBitsToDevice(
                dc,
                at.x,
                at.y,
                self.width as u32,
                rows,
                0,
                0,
                0,
                rows,
                self.pixels.as_ptr().cast(),
                &self.info(),
                0,
            ) > 0
        }
    }
}

impl tagRECT {
    pub(crate) fn positive_extent(self) -> Option<(i32, i32)> {
        let w = self.right.checked_sub(self.left)?;
        let h = self.bottom.checked_sub(self.top)?;
        (w > 0 && h > 0).then_some((w, h))
    }
}

impl SavedDc {
    pub(crate) fn device_extent(&self, r: tagRECT) -> Option<(i32, i32)> {
        let mut corners = [
            tagPOINT {
                x: r.left,
                y: r.top,
            },
            tagPOINT {
                x: r.right,
                y: r.bottom,
            },
        ];
        // SAFETY: both corners are writable and the guard keeps the
        // destination on the thread that saved its mapping.
        if unsafe { LPtoDP(self.dc(), corners.as_mut_ptr(), 2) } == 0 {
            return None;
        }
        tagRECT {
            left: corners[0].x,
            top: corners[0].y,
            right: corners[1].x,
            bottom: corners[1].y,
        }
        .positive_extent()
    }

    pub(crate) fn stretch(&mut self, r: tagRECT, image: Dib32<'_>) -> bool {
        let Some(w) = r.right.checked_sub(r.left) else {
            return false;
        };
        let Some(h) = r.bottom.checked_sub(r.top) else {
            return false;
        };
        if w == 0 || h == 0 {
            return false;
        }
        // SAFETY: preserve signed logical extents for mirrored axes.
        // This DC owns the destination. The input header and pixels
        // agree in size and remain live through this synchronous call.
        // The guard restores the old stretch mode on every exit.
        unsafe {
            if SetStretchBltMode(self.dc(), 4) == 0 {
                return false;
            }
            StretchDIBits(
                self.dc(),
                r.left,
                r.top,
                w,
                h,
                0,
                0,
                image.width,
                image.height.abs(),
                image.pixels.as_ptr().cast(),
                &image.info(),
                0,
                13369376,
            ) > 0
        }
    }
}

#[test]
fn dib_grids_reject_partial_rows_and_invalid_dimensions() {
    let pixels = [0x11223344; 6];
    for (w, h) in [
        (0, 1),
        (3, 0),
        (-3, 2),
        (3, -2),
        (2, i32::MIN),
        (3, 3),
        (6, 2),
        (i32::MAX, i32::MAX),
        (2, 2),
    ] {
        assert!(Dib32::bottom_up(w, h, &pixels).is_none());
        assert!(Dib32::top_down(w, h, &pixels).is_none());
    }
    assert_eq!(
        Dib32::bottom_up(3, 2, &pixels)
            .unwrap()
            .info()
            .bmiHeader
            .biHeight,
        2
    );
    assert_eq!(
        Dib32::top_down(3, 2, &pixels)
            .unwrap()
            .info()
            .bmiHeader
            .biHeight,
        -2
    );
    let rect = tagRECT {
        left: i32::MIN,
        right: i32::MAX,
        top: 0,
        bottom: 12,
    };
    assert!(rect.positive_extent().is_none());
}

#[test]
fn dib_transfer_respects_row_order_and_restores_the_destination() {
    let mut surface = MemorySurface::dib(2, -2).unwrap();
    let r = tagRECT {
        left: 0,
        top: 0,
        right: 2,
        bottom: 2,
    };
    let pixels = [0x12u32, 0x34, 0x56, 0x78];
    // SAFETY: the surface and DC are private. Every drawing guard
    // ends before the bitmap is mapped or a second guard starts.
    unsafe {
        let previous = SetStretchBltMode(surface.dc(), 3);
        assert_ne!(previous, 0);
        for (image, expected) in [
            (Dib32::top_down(2, 2, &pixels).unwrap(), pixels),
            (
                Dib32::bottom_up(2, 2, &pixels).unwrap(),
                [0x56, 0x78, 0x12, 0x34],
            ),
        ] {
            let mut target = SavedDc::save(surface.dc()).unwrap();
            assert_eq!(target.device_extent(r), Some((2, 2)));
            assert!(target.stretch(r, image));
            assert!(target.restore());
            assert_eq!(SetStretchBltMode(surface.dc(), 3), 3);
            assert_eq!(surface.pixels_mut().unwrap(), &expected);
        }
        assert!(Dib32::top_down(2, 2, &pixels)
            .unwrap()
            .copy_to(surface.dc(), tagPOINT { x: 0, y: 0 }));
        assert_eq!(surface.pixels_mut().unwrap(), &pixels);
    }
}

impl MemorySurface {
    fn select(dc: MemoryDc, bitmap: OwnedBitmap) -> Option<Self> {
        // SAFETY: both handles were just created on this thread. No other DC
        // can have the new bitmap selected.
        let previous = NonNull::new(unsafe { SelectObject(dc.raw(), bitmap.handle()) })?;
        if previous.as_ptr() as isize == -1 {
            return None;
        }
        Some(Self {
            dc,
            bitmap: Some(bitmap),
            previous,
        })
    }

    /// # Safety
    /// The reference must be a live DC on this thread.
    pub unsafe fn compatible(reference: *mut c_void, width: i32, height: i32) -> Option<Self> {
        if reference.is_null() || width <= 0 || height <= 0 {
            return None;
        }
        // SAFETY: both objects are created against the supplied display DC.
        let dc = unsafe { MemoryDc::create(reference) }?;
        let handle = NonNull::new(unsafe { CreateCompatibleBitmap(reference, width, height) })?;
        Self::select(
            dc,
            OwnedBitmap {
                handle,
                mapping: None,
            },
        )
    }

    /// Populate a new bitmap before exposing its DC to a renderer.
    pub(crate) fn initialized(
        width: i32,
        height: i32,
        init: impl FnOnce(&mut [u32]),
    ) -> Option<Self> {
        let mut surface = Self::dib(width, height)?;
        // SAFETY: no drawing has been issued and the handle is still private.
        // Only the pixels are lent to the initializer. The slice cannot escape.
        init(unsafe { surface.pixels_mut()? });
        Some(surface)
    }

    /// A negative height selects top-down rows. 32-bit rows have no padding.
    pub(crate) fn dib(width: i32, height: i32) -> Option<Self> {
        let len = dib_pixels(width, height)?;
        // SAFETY: null selects the screen. No input handles are borrowed.
        let dc = unsafe { MemoryDc::create(null_mut()) }?;
        let mut info = tagBITMAPINFO {
            bmiHeader: tagBITMAPINFOHEADER {
                biSize: size_of::<tagBITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut address = null_mut();
        // SAFETY: uncompressed RGB image. Both output and header are local.
        let handle = NonNull::new(unsafe {
            CreateDIBSection(dc.raw(), &mut info, 0, &mut address, null_mut(), 0)
        })?;
        let mut bitmap = OwnedBitmap {
            handle,
            mapping: None,
        };
        let ptr = NonNull::new(address.cast::<u32>())?;
        if !ptr.as_ptr().is_aligned() {
            return None;
        }
        // SAFETY: a successful 32-bit DIB provides exactly width * rows
        // writable pixels. Initialize them before a partial draw can fail.
        unsafe {
            ptr.as_ptr().write_bytes(0, len);
        }
        bitmap.mapping = Some((ptr, len));
        Self::select(dc, bitmap)
    }

    pub fn dc(&self) -> *mut c_void {
        self.dc.raw()
    }

    /// # Safety
    /// All drawing to the selected bitmap must have finished. Do not use dc
    /// or enter a message loop until the returned borrow ends.
    pub(crate) unsafe fn pixels_mut(&mut self) -> Option<&mut [u32]> {
        // SAFETY: the caller has exclusive access between drawing operations.
        unsafe { self.bitmap.as_mut()?.pixels_mut() }
    }

    pub(crate) fn finish(mut self) -> OwnedBitmap {
        // Drop restores the previous selection and deletes the DC before
        // the caller receives the bitmap or accesses mapped pixels.
        self.bitmap.take().expect("surface always owns a bitmap")
    }
}

impl Drop for MemorySurface {
    fn drop(&mut self) {
        // SAFETY: previous came from selecting the uniquely owned bitmap.
        unsafe {
            SelectObject(self.dc.raw(), self.previous.as_ptr());
        }
    }
}

/// All selections in a drawing borrow the same private surface. It cannot
/// be finished, mapped, or used by another drawing until the guard ends.
pub(crate) struct SurfaceDrawing<'a> {
    saved: SavedDc,
    _surface: &'a mut MemorySurface,
}

impl MemorySurface {
    pub(crate) fn drawing(&mut self) -> Option<SurfaceDrawing<'_>> {
        // SAFETY: the exclusive borrow keeps this DC alive on this thread.
        let saved = unsafe { SavedDc::save(self.dc()) }?;
        Some(SurfaceDrawing {
            saved,
            _surface: self,
        })
    }
}

impl MemoryDc {
    pub(crate) fn measure(&mut self, font: &UiFont, text: &[u16]) -> Option<tagSIZE> {
        // SAFETY: both owners outlive the temporary font selection.
        unsafe { font.select(self.raw()) }?.measure(text)
    }
}

impl SurfaceDrawing<'_> {
    fn dc(&self) -> *mut c_void {
        self.saved.handle.as_ptr()
    }

    /// # Safety
    /// Lend a live UI font or null until the end of this drawing.
    pub(crate) unsafe fn use_font(&mut self, font: *mut c_void) {
        if !font.is_null() {
            // SAFETY: the owner outlives this drawing. RestoreDC deselects it.
            unsafe {
                SelectObject(self.dc(), font);
            }
        }
    }

    pub(crate) fn text<'a>(&'a mut self, font: &'a UiFont) -> Option<TextRun<'a>> {
        // SAFETY: the run borrows both owners and restores the nested state.
        unsafe { font.select(self.dc()) }
    }

    pub(crate) fn pen<'a>(&'a mut self, pen: &'a Pen) -> Option<Stroke<'a>> {
        self.saved.pen(pen)
    }
    pub(crate) fn transparent(&mut self) {
        self.saved.transparent()
    }
    pub(crate) fn centered(&mut self, rect: tagRECT, ink: u32, text: &[u16]) {
        self.saved.centered(rect, ink, text)
    }
    pub(crate) fn frame(&mut self, rect: tagRECT, color: u32) {
        self.saved.frame(rect, color)
    }
    pub(crate) fn fill(&mut self, rect: tagRECT, color: u32) {
        self.saved.fill(rect, color)
    }
    pub(crate) fn ellipse(&mut self, rect: tagRECT, pen: u32, brush: u32) {
        self.saved.ellipse(rect, pen, brush)
    }
    pub(crate) fn rectangle(&mut self, rect: tagRECT, pen: u32, brush: u32) {
        self.saved.rectangle(rect, pen, brush)
    }
    pub(crate) fn line(&mut self, a: tagPOINT, b: tagPOINT, pen: u32) {
        self.saved.line(a, b, pen)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum LabelAlignment {
    Left,
    Center,
    Right,
}

impl SavedDc {
    /// Map a logical page onto the supplied viewport, restoring all four
    /// settings with the saved DC even if one of the mapping calls fails.
    pub(crate) fn map_viewport(
        &mut self,
        logical: [i32; 2],
        size: [i32; 2],
        origin: tagPOINT,
    ) -> bool {
        if logical.contains(&0) || size.contains(&0) {
            return false;
        }
        let dc = self.dc();
        // SAFETY: this guard owns the mapping level. All arguments are
        // coordinates or null pointers for unneeded previous values.
        unsafe {
            SetMapMode(dc, 8) != 0
                && SetWindowExtEx(dc, logical[0], logical[1], null_mut()) != 0
                && SetViewportExtEx(dc, size[0], size[1], null_mut()) != 0
                && SetViewportOrgEx(dc, origin.x, origin.y, null_mut()) != 0
        }
    }

    pub(crate) fn offset_viewport(&mut self, x: i32, y: i32) -> bool {
        // SAFETY: only scalar offsets are consumed on the saved DC.
        unsafe { OffsetViewportOrgEx(self.dc(), x, y, null_mut()) != 0 }
    }

    pub(crate) fn measure_label(&self, text: &[u16]) -> Option<tagSIZE> {
        let n = i32::try_from(text.len()).ok()?;
        let mut result = tagSIZE::default();
        // SAFETY: GDI reads exactly n UTF-16 units and initializes the
        // local result on success. It retains neither address.
        let ok =
            unsafe { GetTextExtentPoint32W(self.dc(), text.as_ptr().cast_mut(), n, &mut result) };
        (ok != 0).then_some(result)
    }

    /// # Safety
    /// The supplied UI font may be null, otherwise its owner must keep
    /// it alive until the saved state is restored.
    pub(crate) unsafe fn transparent_font(&mut self, font: *mut c_void) {
        unsafe {
            SetBkMode(self.dc(), 1);
        }
        if !font.is_null() {
            unsafe { SelectObject(self.dc(), font) };
        }
    }

    pub(crate) fn label(
        &mut self,
        rect: tagRECT,
        ink: u32,
        text: &[u16],
        align: LabelAlignment,
        ellipsis: bool,
    ) {
        draw_aligned(self, rect, ink, wide_content(text), align, ellipsis);
    }

    /// Intersect a drawing's saved clip with a polygon and blend one
    /// compatible color pixel across it. The caller restores the clip by
    /// dropping the saved level before drawing any outline.
    pub(crate) fn blend_polygon(&mut self, points: &[tagPOINT], color: u32, opacity: u8) -> bool {
        let Ok(n) = i32::try_from(points.len()) else {
            return false;
        };
        if n < 3 {
            return false;
        }
        let dc = self.handle.as_ptr();
        // SAFETY: GDI reads exactly the supplied points and copies them
        // into a new region. The saved DC stays on its owning thread.
        let Some(region) =
            NonNull::new(unsafe { CreatePolygonRgn(points.as_ptr().cast_mut(), n, 1) })
                .map(DrawingObject)
        else {
            return false;
        };
        let mut clip = tagRECT::default();
        // SAFETY: the clip is copied by GDI, and the rectangle is writable.
        if unsafe { ExtSelectClipRgn(dc, region.raw(), 1) } <= 1
            || unsafe { GetClipBox(dc, &mut clip) } <= 1
        {
            return false;
        }
        let (Some(width), Some(height)) = (
            clip.right.checked_sub(clip.left),
            clip.bottom.checked_sub(clip.top),
        ) else {
            return false;
        };
        if width <= 0 || height <= 0 {
            return false;
        }
        // SAFETY: the saved destination outlives this independent bitmap.
        // MemorySurface owns both the selection and its compatible DC.
        let Some(source) = (unsafe { MemorySurface::compatible(dc, 1, 1) }) else {
            return false;
        };
        if unsafe { SetPixelV(source.dc(), 0, 0, color) } == 0 {
            return false;
        }
        let mode = _BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: 0,
        };
        // SAFETY: the single pixel was initialized and the target rectangle
        // came from this DC's current clip. Both DCs are live and distinct.
        unsafe {
            AlphaBlend(
                dc,
                clip.left,
                clip.top,
                width,
                height,
                source.dc(),
                0,
                0,
                1,
                1,
                mode,
            ) != 0
        }
    }

    /// Borrow only for synchronous drawing under this saved state.
    pub(crate) fn dc(&self) -> *mut c_void {
        self.handle.as_ptr()
    }

    pub(crate) fn visible(&self, mut rect: tagRECT) -> bool {
        // SAFETY: GDI reads a local rectangle on the borrowed DC.
        rect.right > rect.left
            && rect.bottom > rect.top
            && unsafe { RectVisible(self.dc(), &mut rect) != 0 }
    }

    pub(crate) fn clip(&mut self, r: tagRECT) -> bool {
        // SAFETY: only coordinates on the saved DC. Drop restores the clip.
        unsafe { IntersectClipRect(self.dc(), r.left, r.top, r.right, r.bottom) > 0 }
    }

    pub(crate) fn polygon(&mut self, points: &[tagPOINT], pen: u32, brush: u32) {
        let Ok(count) = i32::try_from(points.len()) else {
            return;
        };
        if count < 2 {
            return;
        }
        self.ink(pen, brush);
        // SAFETY: Polygon reads the checked slice synchronously.
        unsafe { Polygon(self.dc(), points.as_ptr(), count) };
    }

    pub(crate) fn polyline(&mut self, points: &[tagPOINT], color: u32) {
        let Ok(count) = i32::try_from(points.len()) else {
            return;
        };
        if count < 2 {
            return;
        }
        self.ink(color, color);
        // SAFETY: Polyline borrows exactly the supplied initialized points.
        unsafe { Polyline(self.dc(), points.as_ptr(), count) };
    }

    pub(crate) fn pen<'a>(&'a mut self, pen: &'a Pen) -> Option<Stroke<'a>> {
        // SAFETY: this stroke cannot outlive either the pen or the drawing.
        unsafe { pen.select(self.dc()) }
    }

    pub(crate) fn transparent(&mut self) {
        // SAFETY: only a scalar setting on the borrowed DC.
        unsafe {
            SetBkMode(self.dc(), 1);
        }
    }

    pub(crate) fn text_height(&self) -> i32 {
        let mut metrics = tagTEXTMETRICW::default();
        // SAFETY: GDI writes only the local metrics on this live DC.
        unsafe {
            GetTextMetricsW(self.dc(), &mut metrics);
        }
        metrics.tmHeight
    }

    pub(crate) fn clear_window(&mut self, mut bounds: tagRECT) {
        // SAFETY: the system owns the brush. FillRect only borrows it.
        unsafe {
            FillRect(self.dc(), &mut bounds, GetSysColorBrush(5));
        }
    }

    /// Center each explicit line. Keep labels literal and truncate long lines.
    pub(crate) fn window_caption(&mut self, bounds: tagRECT, text: &[u16]) {
        self.draw_window_text(bounds, text, 32768)
    }

    pub(crate) fn wrapped_caption(&mut self, bounds: tagRECT, text: &[u16]) {
        self.draw_window_text(bounds, text, 16)
    }

    pub(crate) fn window_colors(&self) -> (u32, u32) {
        (GetSysColor(8), GetSysColor(5))
    }

    pub(crate) fn text_at(&mut self, at: tagPOINT, ink: u32, text: &[u16]) -> bool {
        let text = wide_content(text);
        let Ok(n) = i32::try_from(text.len()) else {
            return false;
        };
        if n == 0 {
            return true;
        }
        self.transparent();
        // SAFETY: TextOutW reads the counted slice during this call only.
        unsafe {
            SetTextColor(self.dc(), ink);
            TextOutW(self.dc(), at.x, at.y, text.as_ptr().cast_mut(), n) != 0
        }
    }

    pub(crate) fn gray_text(&self) -> u32 {
        GetSysColor(17)
    }

    fn draw_window_text(&mut self, mut bounds: tagRECT, text: &[u16], layout: u32) {
        let text = wide_content(text);
        let Ok(length) = i32::try_from(text.len()) else {
            return;
        };
        if length == 0 {
            return;
        }
        self.transparent();
        // SAFETY: DT_MODIFYSTRING is absent. GDI reads only the supplied
        // UTF-16 units, and the saved level restores the previous ink and mode.
        unsafe {
            SetTextColor(self.dc(), GetSysColor(8));
            DrawTextW(
                self.dc(),
                text.as_ptr().cast_mut(),
                length,
                &mut bounds,
                1 | 2048 | layout,
            );
        }
    }

    /// Draw a centered paragraph within the supplied bounds. A bottom
    /// caption shrinks to the measured height when it fits. Return its top
    /// so a diagram can use the space above it.
    pub(crate) fn diagram_caption(
        &mut self,
        mut bounds: tagRECT,
        ink: u32,
        text: &[u16],
        bottom: bool,
    ) -> Option<i32> {
        let text = wide_content(text);
        let count = i32::try_from(text.len()).ok()?;
        let style = 1 | 16 | 2048;
        self.transparent();
        // SAFETY: GDI reads exactly the bounded UTF-16 input. Only the
        // temporary measurement and destination rectangles may be changed.
        unsafe {
            SetTextColor(self.dc(), ink);
            if bottom {
                let mut measured = bounds;
                DrawTextW(
                    self.dc(),
                    text.as_ptr().cast_mut(),
                    count,
                    &mut measured,
                    style | 1024,
                );
                let height = measured.bottom.checked_sub(measured.top)?;
                bounds.top = bounds.top.max(bounds.bottom.checked_sub(height)?);
            }
            let result = bounds.top;
            DrawTextW(
                self.dc(),
                text.as_ptr().cast_mut(),
                count,
                &mut bounds,
                style,
            );
            Some(result)
        }
    }

    /// A scatter plot selects one brush and a null pen for all samples.
    pub(crate) fn dots(&mut self, samples: impl IntoIterator<Item = (tagRECT, u32)>) {
        let dc = self.dc();
        // SAFETY: both stock objects are process-owned. The saved level
        // restores the selections and brush color, even on an early exit.
        unsafe {
            SelectObject(dc, GetStockObject(18));
            SelectObject(dc, GetStockObject(8));
        }
        for (r, ink) in samples {
            unsafe {
                SetDCBrushColor(dc, ink);
                Ellipse(dc, r.left, r.top, r.right, r.bottom);
            }
        }
    }

    pub(crate) fn paragraph(&mut self, mut rect: tagRECT, ink: u32, text: &[u16]) {
        let text = wide_content(text);
        let Ok(count) = i32::try_from(text.len()) else {
            return;
        };
        if count == 0 {
            return;
        }
        self.transparent();
        // SAFETY: this counted UTF-16 input is read only. The layout
        // flags use wrapping and ellipsis without DT_MODIFYSTRING.
        unsafe {
            SetTextColor(self.dc(), ink);
            DrawTextW(
                self.dc(),
                text.as_ptr().cast_mut(),
                count,
                &mut rect,
                16 | 2048 | 8192,
            );
        }
    }

    /// Return the first row below a centered, wrapped heading.
    pub(crate) fn wrapped_heading(
        &mut self,
        bounds: tagRECT,
        ink: u32,
        text: &[u16],
    ) -> Option<i32> {
        self.wrapped_banner(bounds, ink, text, false)
    }

    /// Measure and draw a centered, wrapped footer. Return the lower
    /// edge available to the diagram, with the same inset above the text.
    pub(crate) fn wrapped_footer(
        &mut self,
        bounds: tagRECT,
        inset: i32,
        ink: u32,
        text: &[u16],
    ) -> Option<i32> {
        let rect = tagRECT {
            left: bounds.left.checked_add(inset)?,
            right: bounds.right.checked_sub(inset)?,
            top: bounds.top.checked_add(inset)?,
            bottom: bounds.bottom.checked_sub(inset)?,
        };
        self.wrapped_banner(rect, ink, text, true)?
            .checked_sub(inset)
    }

    fn wrapped_banner(
        &mut self,
        bounds: tagRECT,
        ink: u32,
        text: &[u16],
        footer: bool,
    ) -> Option<i32> {
        let text = wide_content(text);
        let count = i32::try_from(text.len()).ok()?;
        let style = 16 | 1 | 2048;
        let mut rect = bounds;
        // SAFETY: neither draw modifies the input. The count is in UTF-16
        // units, and DT_CALCRECT writes only the local rectangle.
        unsafe {
            SetTextColor(self.dc(), ink);
            let height = DrawTextW(
                self.dc(),
                text.as_ptr().cast_mut(),
                count,
                &mut rect,
                style | 1024,
            );
            rect = bounds;
            if footer {
                rect.top = rect.bottom.checked_sub(height)?;
            } else {
                rect.bottom = rect.top.checked_add(height)?;
            }
            DrawTextW(self.dc(), text.as_ptr().cast_mut(), count, &mut rect, style);
        }
        Some(if footer { rect.top } else { rect.bottom })
    }

    pub(crate) fn centered(&mut self, rect: tagRECT, ink: u32, text: &[u16]) {
        draw_centered(self, rect, ink, text, false);
    }

    pub(crate) fn focus_rectangle(&mut self, mut bounds: tagRECT) {
        // SAFETY: the saved DC is live and the local rectangle is
        // borrowed only for this synchronous drawing operation.
        unsafe {
            DrawFocusRect(self.dc(), &mut bounds);
        }
    }

    pub(crate) fn frame(&mut self, mut bounds: tagRECT, color: u32) {
        let dc = self.dc();
        // SAFETY: the stock brush is process-owned. GDI borrows only the
        // rectangle for the duration of this call.
        unsafe {
            SetDCBrushColor(dc, color);
            FrameRect(dc, &mut bounds, GetStockObject(18));
        }
    }

    pub(crate) fn fill(&mut self, mut bounds: tagRECT, color: u32) {
        let dc = self.dc();
        // SAFETY: as above, with no retained reference to bounds.
        unsafe {
            SetDCBrushColor(dc, color);
            FillRect(dc, &mut bounds, GetStockObject(18));
        }
    }

    fn ink(&mut self, pen: u32, brush: u32) {
        let dc = self.dc();
        // SAFETY: stock DC pen and brush have process lifetime. All colors
        // and selections are restored when this drawing ends.
        unsafe {
            SelectObject(dc, GetStockObject(18));
            SelectObject(dc, GetStockObject(19));
            SetDCPenColor(dc, pen);
            SetDCBrushColor(dc, brush);
        }
    }

    pub(crate) fn ellipse(&mut self, b: tagRECT, pen: u32, brush: u32) {
        self.ink(pen, brush);
        // SAFETY: only rectangle coordinates on the saved DC.
        unsafe {
            Ellipse(self.dc(), b.left, b.top, b.right, b.bottom);
        }
    }

    pub(crate) fn rectangle(&mut self, b: tagRECT, pen: u32, brush: u32) {
        self.ink(pen, brush);
        // SAFETY: only rectangle coordinates on the saved DC.
        unsafe {
            Rectangle(self.dc(), b.left, b.top, b.right, b.bottom);
        }
    }

    pub(crate) fn line(&mut self, a: tagPOINT, b: tagPOINT, pen: u32) {
        let dc = self.dc();
        // SAFETY: the stock pen outlives the drawing. No previous position
        // is requested from MoveToEx.
        unsafe {
            SelectObject(dc, GetStockObject(19));
            SetDCPenColor(dc, pen);
            MoveToEx(dc, a.x, a.y, null_mut());
            LineTo(dc, b.x, b.y);
        }
    }
}

impl Stroke<'_> {
    pub(crate) fn rounded(&self, b: tagRECT, diameter: i32, fill: u32) -> bool {
        self.with_brush(Some(fill), |dc| {
            // SAFETY: the pen and brush are selected on the borrowed DC.
            unsafe { RoundRect(dc, b.left, b.top, b.right, b.bottom, diameter, diameter) != 0 }
        })
    }
}

impl TextRun<'_> {
    pub(crate) fn centered_label(&self, bounds: tagRECT, ink: u32, text: &[u16]) {
        draw_centered(&self.saved, bounds, ink, text, true);
    }
}

fn draw_centered(state: &SavedDc, bounds: tagRECT, ink: u32, text: &[u16], ellipsis: bool) {
    draw_aligned(state, bounds, ink, text, LabelAlignment::Center, ellipsis);
}

fn draw_aligned(
    state: &SavedDc,
    mut bounds: tagRECT,
    ink: u32,
    text: &[u16],
    align: LabelAlignment,
    ellipsis: bool,
) {
    let Ok(count) = i32::try_from(text.len()) else {
        return;
    };
    if count == 0 {
        return;
    }
    let side = match align {
        LabelAlignment::Left => 0,
        LabelAlignment::Center => 1,
        LabelAlignment::Right => 2,
    };
    let flags = 32 | side | 4 | 2048 | if ellipsis { 32768 } else { 0 };
    let dc = state.handle.as_ptr();
    // SAFETY: a single literal line, with no accelerator parsing or
    // DT_MODIFYSTRING. DrawTextW reads exactly count units synchronously.
    unsafe {
        SetTextColor(dc, ink);
        DrawTextW(dc, text.as_ptr().cast_mut(), count, &mut bounds, flags);
    }
}

#[test]
fn translucent_polygon_restores_the_clip_on_success_and_empty_intersection() {
    let surface = MemorySurface::dib(50, 30).unwrap();
    let dc = surface.dc();
    let clip = || {
        let mut rect = tagRECT::default();
        // SAFETY: surface is live and the output is local to this call.
        let kind = unsafe { GetClipBox(dc, &mut rect) };
        (kind, rect.left, rect.top, rect.right, rect.bottom)
    };
    let original = clip();
    for (x, painted) in [(4, true), (52, false), (7, true)] {
        {
            // SAFETY: the saved state is dropped before the surface.
            let mut state = unsafe { SavedDc::save(dc) }.unwrap();
            let vertices = [
                tagPOINT { x, y: 2 },
                tagPOINT { x: x + 10, y: 2 },
                tagPOINT { x: x + 10, y: 12 },
                tagPOINT { x, y: 12 },
            ];
            assert!(!state.blend_polygon(&vertices[..2], 0x332211, 89));
            assert_eq!(state.blend_polygon(&vertices, 0x332211, 89), painted);
            assert_ne!(clip(), original);
        }
        assert_eq!(clip(), original);
    }
}

#[test]
fn surface_drawing_restores_stock_objects_and_text_state() {
    let mut surface = MemorySurface::dib(80, 40).unwrap();
    let dc = surface.dc();
    // SAFETY: the private surface owns this live DC for the test.
    let set = || unsafe {
        (
            SelectObject(dc, GetStockObject(7)),
            SelectObject(dc, GetStockObject(0)),
            SelectObject(dc, GetStockObject(13)),
            SetTextColor(dc, 0x0000ff),
            SetBkMode(dc, 2),
        )
    };
    set();
    let before = set();
    {
        let mut paint = surface.drawing().unwrap();
        let bounds = tagRECT {
            left: 0,
            top: 0,
            right: 80,
            bottom: 40,
        };
        paint.transparent();
        paint.ellipse(bounds, 0x220011, 0x999999);
        paint.frame(bounds, 0x113355);
        let font = UiFont::new(-13, 0, 400, false, false, 4).unwrap();
        let text: Vec<_> = "Room".encode_utf16().collect();
        paint
            .text(&font)
            .unwrap()
            .centered_label(bounds, 0x333333, &text);
        paint.centered(bounds, 0x339900, &text);
    }
    assert_eq!(before, set());
    let mut bitmap = surface.finish();
    // SAFETY: the DC has been released and no other GDI user exists.
    let pixels = unsafe { bitmap.pixels_mut().unwrap() };
    assert!(pixels.iter().any(|&p| p != 0));
}

#[test]
fn bitmap_dimensions_include_top_down_images_and_reject_overflow() {
    assert_eq!(dib_pixels(37, -21), Some(777));
    assert_eq!(dib_pixels(8192, 8192), Some(67_108_864));
    for (width, height) in [
        (0, 1),
        (-1, 1),
        (1, 0),
        (1, i32::MIN),
        (65536, 65536),
        (i32::MAX, 1),
    ] {
        assert!(dib_pixels(width, height).is_none());
    }
}

#[test]
fn gdi_mapping_stays_valid_after_dc_release() {
    for height in [11, -11] {
        let surface = MemorySurface::dib(7, height).unwrap();
        let mut bitmap = surface.finish();
        // SAFETY: no other user has seen this bitmap, and the DC is gone.
        let pixels = unsafe { bitmap.pixels_mut() }.unwrap();
        assert_eq!(pixels.len(), 77);
        assert!(pixels.iter().all(|&value| value == 0));
        pixels[76] = 0x123456;
        assert_eq!(
            unsafe { bitmap.pixels_mut() }.unwrap().last(),
            Some(&0x123456)
        );
    }
}

#[test]
fn cached_bitmap_can_be_reselected_after_each_draw() {
    let bitmap = MemorySurface::dib(11, -7).unwrap().finish();
    for _ in 0..64 {
        let source = bitmap.source().unwrap();
        assert!(!source.dc().is_null());
    }
}

/// A printer or a metafile DC lent for one draw callback.
pub(crate) struct PrintCanvas<'a> {
    dc: NonNull<c_void>,
    scope: std::marker::PhantomData<&'a mut ()>,
}

impl PrintCanvas<'_> {
    pub(crate) fn dc(&self) -> *mut c_void {
        self.dc.as_ptr()
    }
}

pub(crate) trait PrintDocument {
    /// A negative result is an error. Zero cancels before StartDoc.
    fn prepare(&mut self, area: PrintArea) -> i32;
    fn draw(&mut self, canvas: PrintCanvas<'_>, page: usize) -> bool;
}

struct PrintSession<'a> {
    document: std::cell::RefCell<&'a mut dyn PrintDocument>,
    pages: std::cell::Cell<usize>,
}

impl<'a> PrintSession<'a> {
    fn new(job: &'a mut dyn PrintDocument) -> Self {
        Self {
            document: std::cell::RefCell::new(job),
            pages: std::cell::Cell::new(0),
        }
    }

    fn prepare(&self, area: PrintArea) -> i32 {
        let Ok(mut job) = self.document.try_borrow_mut() else {
            return -1;
        };
        self.pages.set(0);
        let count = job.prepare(area);
        self.pages.set(count.max(0) as usize);
        count
    }

    fn draw(&self, canvas: PrintCanvas<'_>, page: i32) -> bool {
        let Ok(index) = usize::try_from(page) else {
            return false;
        };
        index < self.pages.get()
            && self
                .document
                .try_borrow_mut()
                .is_ok_and(|mut job| job.draw(canvas, index))
    }
}

unsafe extern "C" fn prepare_document(area: *mut PrintArea, data: *mut c_void) -> i32 {
    if !on_editor_thread() || area.is_null() || data.is_null() {
        return -1;
    }
    // SAFETY: the host lends an initialized PrintArea. print_document
    // owns the callback state through the synchronous native_print call.
    let session = unsafe { &*data.cast::<PrintSession<'_>>() };
    session.prepare(unsafe { area.read() })
}

unsafe extern "C" fn draw_document(dc: *mut c_void, page: i32, data: *mut c_void) -> bool {
    if !on_editor_thread() || data.is_null() {
        return false;
    }
    let Some(dc) = NonNull::new(dc) else {
        return false;
    };
    // SAFETY: as for prepare_document. The host owns the DC and keeps it
    // valid only during this invocation, including any nested messages.
    let session = unsafe { &*data.cast::<PrintSession<'_>>() };
    session.draw(
        PrintCanvas {
            dc,
            scope: std::marker::PhantomData,
        },
        page,
    )
}

/// # Safety
/// The window must be a live owner on the editor thread. Documents retain
/// no printer DC or borrowed host storage after returning from draw.
pub(crate) unsafe fn print_document(
    owner: *mut c_void,
    title: &[u16],
    job: &mut impl PrintDocument,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let end = title.iter().position(|&ch| ch == 0).unwrap_or(title.len());
    let mut name = title[..end].to_vec();
    name.push(0);
    let _busy = EditorGuard::enter();
    let session = PrintSession::new(job);
    // SAFETY: the host never retains the title, callback or state. The
    // dialog borrows the job through a reentry-checked session.
    unsafe {
        native_print(
            owner,
            name.as_mut_ptr(),
            prepare_document,
            draw_document,
            (&raw const session).cast_mut().cast(),
        )
    }
}

#[test]
fn printing_rejects_out_of_order_nested_and_off_thread_callbacks() {
    struct Job(i32, usize);
    impl PrintDocument for Job {
        fn prepare(&mut self, _: PrintArea) -> i32 {
            self.0
        }
        fn draw(&mut self, _: PrintCanvas<'_>, _: usize) -> bool {
            self.1 += 1;
            true
        }
    }
    let mut job = Job(2, 0);
    let session = PrintSession::new(&mut job);
    let data = (&raw const session).cast_mut().cast();
    let dc = MemoryDc::screen().unwrap();
    let mut area = PrintArea {
        width: 100,
        height: 100,
        dpi_x: 96,
        dpi_y: 96,
        paper_width: 100,
        paper_height: 100,
        offset_x: 0,
        offset_y: 0,
    };
    // SAFETY: the test owns the area, private DC and session throughout.
    unsafe {
        assert_eq!(prepare_document(&mut area, data), -1);
        assert!(!draw_document(dc.raw(), 0, data));
        with_test_editor(|| {
            assert!(!draw_document(dc.raw(), 0, data));
            assert_eq!(prepare_document(&mut area, data), 2);
            let held = session.document.borrow_mut();
            assert_eq!(prepare_document(&mut area, data), -1);
            assert!(!draw_document(dc.raw(), 0, data));
            std::mem::drop(held);
            assert!(!draw_document(dc.raw(), -1, data));
            assert!(!draw_document(dc.raw(), 2, data));
            assert!(!draw_document(null_mut(), 0, data));
            assert!(draw_document(dc.raw(), 1, data));
        });
    }
    assert_eq!(job.1, 1);
}

#[test]
fn shared_images_check_indices_and_keep_the_source_bitmap_available() {
    assert!(ControlImages::slots(0, 1).is_none());
    assert!(ControlImages::new(16, 1, 0).is_none());
    assert!(ControlImages::slots(16, 4097).is_none());
    let icons = ControlImages::slots(16, 2).unwrap();
    let source = MemorySurface::dib(16, -16).unwrap().finish();
    assert_eq!(icons.len(), Some(2));
    assert!(icons.replace(1, &source));
    assert!(!icons.replace(2, &source));
    assert!(!icons.replace(usize::MAX, &source));
    icons.clear();
    assert_eq!(icons.len(), Some(0));
    assert_eq!(icons.add(&source), Some(0));
    std::mem::drop(icons);
    assert!(source.source().is_some());
}
