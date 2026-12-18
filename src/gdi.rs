//! Scoped access to native paint messages and memory bitmaps.
//!
//! The handles are deliberately thread-bound (NonNull is neither Send nor
//! Sync). No caller ever owns the window's DC or the displaced GDI object.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::ptr::NonNull;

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

struct MemoryDc(NonNull<c_void>);

impl MemoryDc {
    unsafe fn create(reference: *mut c_void) -> Option<Self> {
        // SAFETY: the caller supplies a live DC or null for the screen.
        NonNull::new(unsafe { CreateCompatibleDC(reference) }).map(Self)
    }

    fn raw(&self) -> *mut c_void {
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
