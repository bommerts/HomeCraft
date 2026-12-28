use crate::*;
use std::ffi::CStr;
pub(crate) const PICTURE_FILTER: &str = "Images (*.png, *.jpg, *.gif, *.bmp, *.tif, *.webp, *.svg)\0*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff;*.webp;*.svg\0All files\0*.*\0";

#[no_mangle]
pub extern "C" fn picture_filter() -> *mut u16 {
    static FILTER: [u16; PICTURE_FILTER.len() + 1] = utf16(PICTURE_FILTER);
    FILTER.as_ptr().cast_mut()
}

use crate::webp::{MemoryRows, NativeRows, RowSource};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    Jpeg,
    Webp,
}

#[derive(Clone, Copy)]
pub(crate) struct ImageSpec {
    width: i32,
    height: i32,
    format: Format,
    quality: f64,
    dpi: f64,
    alpha: bool,
}

impl ImageSpec {
    pub(crate) fn new(width: i32, height: i32, options: PlanRef<'_>) -> Option<Self> {
        if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
            return None;
        }
        let format = match options.text(c"format").to_bytes() {
            b"" | b"png" => Format::Png,
            b"jpg" => Format::Jpeg,
            b"webp" => Format::Webp,
            _ => return None,
        };
        let dpi = if options.is(c"size", c"inches") {
            clamp(options.number(c"dpi", 300.), 36., 1200.)
        } else {
            96.
        };
        Some(Self {
            width,
            height,
            format,
            dpi,
            quality: clamp(options.number(c"quality", 92.), 10., 100.),
            alpha: options.flag(c"alpha"),
        })
    }

    fn pixels(self) -> usize {
        self.width as usize * self.height as usize
    }
    fn bytes(self) -> usize {
        self.pixels() * 4
    }

    /// # Safety
    /// pixels must be readable for the entire BGRA image until the last
    /// call to rows. Only a native ABI adapter should borrow a raw image.
    unsafe fn native<'a>(self, pixels: *const u8) -> Option<MemoryRows<'a>> {
        if pixels.is_null() {
            return None;
        }
        // SAFETY: dimensions are in 1..=16384 and the caller supplies the
        // complete initialized image, with four bytes for each pixel.
        let pixels = unsafe { std::slice::from_raw_parts(pixels, self.bytes()) };
        MemoryRows::new(pixels, self.width, self.height)
    }

    /// Check each borrowed strip before calling the encoder. Plans can be
    /// 16,384 pixels on a side, so pack only one strip, at most 6 MiB.
    fn strips(
        self,
        source: &mut impl RowSource,
        mut write: impl FnMut(u32, u32, &[u8]) -> bool,
    ) -> bool {
        let width = self.width as usize;
        let height = self.height as usize;
        let lines = image_strip(self.width, self.height) as usize;
        let mut packed = Vec::new();
        if !self.alpha {
            let bytes = width * lines * 3;
            if packed.try_reserve_exact(bytes).is_err() {
                return false;
            }
            packed.resize(bytes, 0);
        }
        for y in (0..height).step_by(lines) {
            let count = lines.min(height - y);
            let Some(pixels) = source
                .rows(y, count)
                .filter(|s| s.len() == width * count * 4)
            else {
                return false;
            };
            let (stride, bytes) = if self.alpha {
                (width * 4, pixels)
            } else {
                let bytes = &mut packed[..width * count * 3];
                for (dest, src) in bytes.chunks_exact_mut(3).zip(pixels.chunks_exact(4)) {
                    dest.copy_from_slice(&src[..3]);
                }
                (width * 3, &*bytes)
            };
            if !write(count as u32, stride as u32, bytes) {
                return false;
            }
        }
        true
    }
}

pub(crate) fn bgra_bytes(pixels: &[u32]) -> &[u8] {
    // SAFETY: u32 has four initialized bytes without padding. This view
    // is read-only, has byte alignment and borrows the same storage.
    unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), size_of_val(pixels)) }
}

fn image_quality(bag: &Com<IPropertyBag2>, quality: f64) -> bool {
    let mut key = tagPROPBAG2 {
        pstrName: wide_ptr!("ImageQuality"),
        ..Default::default()
    };
    let mut value = tagVARIANT {
        anon: tagVARIANTPart0 {
            anon: tagVARIANTPart0Part0 {
                vt: VT_R4 as u16,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                anon: tagVARIANTPart0Part0Part0 {
                    fltVal: (quality * 0.01) as f32,
                },
            },
        },
    };
    let ptr = bag.ptr();
    // SAFETY: the property and VT_R4 value live for this synchronous call.
    unsafe { ((*(*ptr).lpVtbl).Write)(ptr, 1, &mut key, &mut value) >= 0 }
}

// WIC consumes one checked strip at a time. The factory, destination
// stream and frame all stay on the caller's apartment until commit.
fn encode_wic(
    factory: &ComRef<'_, IWICImagingFactory>,
    stream: &Com<IStream>,
    spec: ImageSpec,
    source: &mut impl RowSource,
) -> bool {
    let factory = factory.ptr();
    let container = match spec.format {
        Format::Jpeg => &raw const GUID_ContainerFormatJpeg,
        Format::Png => &raw const GUID_ContainerFormatPng,
        Format::Webp => return false,
    };
    let mut encoder = null_mut();
    // SAFETY: each factory method receives an output slot matching the
    // requested interface. Capture the returned reference before continuing.
    if unsafe { ((*(*factory).lpVtbl).CreateEncoder)(factory, container, null_mut(), &mut encoder) }
        < 0
    {
        return false;
    }
    let Some(encoder) = (unsafe { Com::from_raw(encoder) }) else {
        return false;
    };
    let enc = encoder.ptr();
    if unsafe { ((*(*enc).lpVtbl).Initialize)(enc, stream.ptr(), WICBitmapEncoderNoCache) } < 0 {
        return false;
    }
    let mut frame = null_mut();
    let mut bag = null_mut();
    let jpeg = spec.format == Format::Jpeg;
    // SAFETY: request a property bag only when the codec uses one. Both
    // interface owners are established before attempting configuration.
    let result = unsafe {
        ((*(*enc).lpVtbl).CreateNewFrame)(enc, &mut frame, if jpeg { &mut bag } else { null_mut() })
    };
    let frame = unsafe { Com::from_raw(frame) };
    let bag = unsafe { Com::from_raw(bag) };
    let Some(frame) = frame.filter(|_| result >= 0) else {
        return false;
    };
    if jpeg && !bag.as_ref().is_some_and(|b| image_quality(b, spec.quality)) {
        return false;
    }
    let frame_ptr = frame.ptr();
    // SAFETY: these read-only WIC pixel format GUIDs are linked for
    // the lifetime of the process. WIC receives a writable local copy.
    let requested = unsafe {
        if spec.alpha {
            GUID_WICPixelFormat32bppBGRA
        } else {
            GUID_WICPixelFormat24bppBGR
        }
    };
    let mut format = requested;
    // SAFETY: the frame owns its vtable, and the descriptor contains
    // positive dimensions from ImageSpec. Reject any format substitution
    // before a single strip is sent to the encoder.
    let table = unsafe { &*(*frame_ptr).lpVtbl };
    let ready = unsafe {
        (table.Initialize)(frame_ptr, bag.as_ref().map_or(null_mut(), Com::ptr)) >= 0
            && (table.SetSize)(frame_ptr, spec.width as u32, spec.height as u32) >= 0
            && (table.SetResolution)(frame_ptr, spec.dpi, spec.dpi) >= 0
            && (table.SetPixelFormat)(frame_ptr, &mut format) >= 0
    };
    if !ready || requested != format {
        return false;
    }
    let written = spec.strips(source, |count, stride, bytes| {
        let Ok(size) = u32::try_from(bytes.len()) else {
            return false;
        };
        if count.checked_mul(stride) != Some(size) {
            return false;
        }
        // SAFETY: WIC reads exactly this strip synchronously. Its
        // declaration omits const. No source reference is retained.
        unsafe {
            (table.WritePixels)(frame_ptr, count, stride, size, bytes.as_ptr().cast_mut()) >= 0
        }
    });
    // SAFETY: the frame and encoder still own their references. Commit
    // the frame first and abandon incomplete output on any failure.
    written && unsafe { (table.Commit)(frame_ptr) >= 0 && ((*(*enc).lpVtbl).Commit)(enc) >= 0 }
}

/// Only a private completed HGLOBAL stream can be borrowed as bytes.
/// The borrowed factory keeps the stream on its original apartment.
struct EncodedStream<'a> {
    stream: Com<IStream>,
    _factory: ComRef<'a, IWICImagingFactory>,
}

impl<'a> EncodedStream<'a> {
    fn create(
        factory: ComRef<'a, IWICImagingFactory>,
        spec: ImageSpec,
        source: &mut impl RowSource,
    ) -> Option<Self> {
        let mut stream = null_mut();
        // SAFETY: a fresh stream allocates its own movable memory and
        // frees it with the final Release, including on encoder failure.
        if unsafe { CreateStreamOnHGlobal(null_mut(), 1, &mut stream) } < 0 {
            return None;
        }
        let stream = unsafe { Com::from_raw(stream) }?;
        encode_wic(&factory, &stream, spec, source).then_some(Self {
            stream,
            _factory: factory,
        })
    }

    fn lock(&mut self) -> Option<StreamBytes<'_>> {
        let ptr = self.stream.ptr();
        let mut stat = std::mem::MaybeUninit::<tagSTATSTG>::uninit();
        let mut memory = null_mut();
        // SAFETY: the stream was created above, with no other writer.
        // NONAME requests no string and the handle stays owned by the stream.
        if unsafe { ((*(*ptr).lpVtbl).Stat)(ptr, stat.as_mut_ptr(), STATFLAG_NONAME as u32) } < 0
            || unsafe { GetHGlobalFromStream(ptr, &mut memory) } < 0
            || memory.is_null()
        {
            return None;
        }
        // SAFETY: only the initialized size field is read. This stream
        // stays mutably borrowed throughout the lifetime of the lock.
        let size = unsafe { (*stat.as_ptr()).cbSize.QuadPart };
        let len = usize::try_from(size).ok()?;
        if len == 0 || len > isize::MAX as usize || len > unsafe { GlobalSize(memory) } {
            return None;
        }
        let data = std::ptr::NonNull::new(unsafe { GlobalLock(memory) }.cast::<u8>())?;
        Some(StreamBytes {
            _stream: &mut self.stream,
            memory,
            data,
            len,
        })
    }

    /// # Safety
    /// The recipient takes the single owned stream reference and must
    /// release it on this apartment before the factory lifetime ends.
    unsafe fn into_native(self) -> *mut IStream {
        self.stream.into_raw()
    }
}

struct StreamBytes<'a> {
    _stream: &'a mut Com<IStream>,
    memory: *mut c_void,
    data: std::ptr::NonNull<u8>,
    len: usize,
}

impl StreamBytes<'_> {
    fn bytes(&self) -> &[u8] {
        // SAFETY: the byte count was checked against the allocation and
        // the encoded extent, and the stream remains locked for this borrow.
        unsafe { std::slice::from_raw_parts(self.data.as_ptr(), self.len) }
    }
}

impl Drop for StreamBytes<'_> {
    fn drop(&mut self) {
        // SAFETY: one successful GlobalLock, before the stream is released.
        unsafe {
            GlobalUnlock(self.memory);
        }
    }
}

/// Publish the temporary image only after committing and closing the
/// stream. The apartment outlives both the stream and its failure cleanup.
struct ImageOutput<'a> {
    _apartment: &'a ComApartment,
    temp: DrawingPath,
    stream: Option<Com<IStream>>,
    published: bool,
}

impl<'a> ImageOutput<'a> {
    fn create(apartment: &'a ComApartment, path: &DrawingPath) -> Option<Self> {
        let temp = staged_path(path)?;
        let mut stream = null_mut();
        // SAFETY: the temporary name is terminated, the out pointer is
        // initialized, and one stream reference is transferred on success.
        let stream = unsafe {
            if SHCreateStreamOnFileEx(temp.as_ptr(), 1 | 16, 128, 1, null_mut(), &mut stream) < 0 {
                return None;
            }
            Com::from_raw(stream)?
        };
        Some(Self {
            _apartment: apartment,
            temp,
            stream: Some(stream),
            published: false,
        })
    }

    fn finish(mut self, path: &DrawingPath, canceled: impl Fn() -> bool) -> bool {
        let Some(stream) = self.stream.take() else {
            return false;
        };
        let ptr = stream.ptr();
        // SAFETY: this reference pins the stream through Commit.
        if unsafe { ((*(*ptr).lpVtbl).Commit)(ptr, STGC_DEFAULT as u32) } < 0 {
            return false;
        }
        std::mem::drop(stream);
        // SAFETY: both names are live and the stream has been closed.
        self.published =
            !canceled() && unsafe { MoveFileExW(self.temp.as_ptr(), path.as_ptr(), 1 | 8) != 0 };
        self.published
    }
}

impl Drop for ImageOutput<'_> {
    fn drop(&mut self) {
        std::mem::drop(self.stream.take());
        if !self.published {
            // SAFETY: only an output successfully created here is removed.
            unsafe {
                DeleteFileW(self.temp.as_ptr());
            }
        }
    }
}

pub(crate) fn save_strips(
    path: &DrawingPath,
    mut spec: ImageSpec,
    source: &mut impl RowSource,
    canceled: impl Fn() -> bool,
) -> bool {
    if path.is_empty() || canceled() {
        return false;
    }
    if spec.format == Format::Webp {
        let Some(file) = StagedFile::create(path) else {
            return false;
        };
        // SAFETY: the staged stream belongs to file and all options are
        // validated. The encoder borrows each strip just until it is consumed.
        let ok = unsafe {
            crate::webp::encode_native(
                file.stream(),
                source,
                spec.width,
                spec.height,
                spec.quality as i32,
            )
        };
        return file.finish(ok && !canceled());
    }
    // Row exports have historically written 24-bit PNG and JPEG files.
    spec.alpha = false;
    let Some(apartment) = ComApartment::try_single_threaded() else {
        return false;
    };
    // SAFETY: the apartment outlives every interface used below.
    let Some(factory) = (unsafe { imaging_factory() }) else {
        return false;
    };
    let Some(file) = ImageOutput::create(&apartment, path) else {
        return false;
    };
    let Some(stream) = file.stream.as_ref() else {
        return false;
    };
    if !encode_wic(&factory.lend(), stream, spec, source) {
        return false;
    }
    file.finish(path, canceled)
}

/// # Safety
/// Supply a terminated path and readable options. The callback's returned
/// strip must be readable for four bytes per pixel until the next request.
/// A non-null cancel pointer must refer to a live interlocked flag.
#[no_mangle]
pub unsafe extern "C" fn save_image_rows(
    path: *mut u16,
    w: i32,
    h: i32,
    options: *mut Json,
    read_rows: Option<PixelRows>,
    source: *mut c_void,
    cancel: *mut i32,
) -> bool {
    let Some(read) = read_rows else {
        return false;
    };
    let Some(mut rows) = NativeRows::new(read, source, w, h) else {
        return false;
    };
    let Some(spec) = ImageSpec::new(w, h, PlanRef::from_raw(options)) else {
        return false;
    };
    let Some(path) = DrawingPath::from_native(path) else {
        return false;
    };
    save_strips(&path, spec, &mut rows, || {
        !cancel.is_null() && load_shared(cancel) != 0
    })
}

/// Encode a borrowed bitmap for PDF and expose only the initialized
/// portion of the PNG. Readers cannot retain the locked storage.
pub(crate) fn with_rgb_png<R>(
    factory: &Com<IWICImagingFactory>,
    width: i32,
    height: i32,
    pixels: &[u8],
    read: impl FnOnce(&[u8]) -> R,
) -> Option<R> {
    let spec = ImageSpec::new(width, height, PlanRef::empty())?;
    let mut rows = MemoryRows::new(pixels, width, height)?;
    let mut stream = EncodedStream::create(factory.lend(), spec, &mut rows)?;
    let data = stream.lock()?;
    Some(read(data.bytes()))
}

/// # Safety
/// The caller supplies a live WIC factory and a complete BGRA image and
/// receives one stream reference, to be released on the same apartment.
#[no_mangle]
pub unsafe extern "C" fn bitmap_png(
    factory: *mut IWICImagingFactory,
    pixels: *mut u8,
    w: u32,
    h: u32,
    alpha: bool,
) -> *mut IStream {
    let Some(mut spec) = ImageSpec::new(w as i32, h as i32, PlanRef::empty()) else {
        return null_mut();
    };
    spec.alpha = alpha;
    let Some(mut rows) = spec.native(pixels) else {
        return null_mut();
    };
    // SAFETY: the C caller retains the original factory and accepts
    // ownership of one completed stream reference in this apartment.
    let Some(factory) = (unsafe { ComRef::from_raw(factory) }) else {
        return null_mut();
    };
    EncodedStream::create(factory, spec, &mut rows)
        .map_or(null_mut(), |s| unsafe { s.into_native() })
}

/// The decoder owns exactly width * height initialized BGRA pixels.
pub(crate) struct DecodedPicture {
    pub(crate) pixels: Vec<u32>,
    width: i32,
    height: i32,
}

impl DecodedPicture {
    pub(crate) fn blank(width: i32, height: i32) -> Option<Self> {
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return None;
        }
        let count = width as usize * height as usize;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(count).ok()?;
        pixels.resize(count, 0);
        Some(Self {
            pixels,
            width,
            height,
        })
    }

    pub(crate) fn colors(&mut self) -> &mut [[u8; 4]] {
        // SAFETY: BGRA is the byte order of a native u32 on Windows. Both
        // types are four bytes, accept every bit pattern, and the result borrows
        // the original pixels exclusively for exactly this slice's lifetime.
        unsafe {
            std::slice::from_raw_parts_mut(self.pixels.as_mut_ptr().cast(), self.pixels.len())
        }
    }

    fn average(&self) -> u32 {
        let mut sums = [0u64; 3];
        let mut weight = 0;
        for pixel in &self.pixels {
            let [b, g, r, a] = pixel.to_le_bytes();
            let alpha = u64::from(a);
            weight += alpha;
            for (sum, channel) in sums.iter_mut().zip([r, g, b]) {
                *sum += alpha * u64::from(channel);
            }
        }
        if weight == 0 {
            return 0xffffff;
        }
        let [r, g, b] = sums.map(|sum| (sum / weight) as u32);
        (r << 16) | (g << 8) | b
    }

    /// # Safety
    /// All three outputs are distinct, writable C storage. The recipient
    /// takes responsibility for freeing a successful result with free().
    pub(crate) unsafe fn write_native(&self, out: *mut *mut u32, w: *mut i32, h: *mut i32) -> bool {
        if out.is_null() || w.is_null() || h.is_null() {
            return false;
        }
        let data = unsafe { malloc(std::mem::size_of_val(self.pixels.as_slice())) }.cast::<u32>();
        if data.is_null() {
            return false;
        }
        // SAFETY: the fresh allocation cannot alias the decoder or outputs.
        unsafe {
            data.copy_from_nonoverlapping(self.pixels.as_ptr(), self.pixels.len());
            out.write(data);
            w.write(self.width);
            h.write(self.height);
        }
        true
    }
}

/// # Safety
/// COM must be initialized until the last factory reference is released.
pub(crate) unsafe fn imaging_factory() -> Option<Com<IWICImagingFactory>> {
    let mut factory = null_mut::<IWICImagingFactory>();
    // SAFETY: the requested interface matches the output pointer type.
    if unsafe {
        CoCreateInstance(
            &raw const CLSID_WICImagingFactory2,
            null_mut(),
            CLSCTX_INPROC_SERVER as u32,
            &raw const IID_IWICImagingFactory,
            (&raw mut factory).cast(),
        )
    } < 0
    {
        return None;
    }
    unsafe { Com::from_raw(factory) }
}

fn bitmap_size(w: u32, h: u32, limit: i32) -> Option<(u32, u32)> {
    if !(1..=4096).contains(&limit)
        || !(1..=32768).contains(&w)
        || !(1..=32768).contains(&h)
        || u64::from(w) * u64::from(h) > 100_000_000
    {
        return None;
    }
    if w.max(h) <= limit as u32 {
        return Some((w, h));
    }
    let ratio = f64::from(limit) / f64::from(w.max(h));
    let scale = |n: u32| (f64::from(n) * ratio).round().max(1.) as u32;
    Some((scale(w), scale(h)))
}

#[test]
fn picture_size_limits_precede_scaling_and_preserve_thin_images() {
    assert_eq!(bitmap_size(32768, 1, 4096), Some((4096, 1)));
    assert_eq!(bitmap_size(1, 32768, 1), Some((1, 1)));
    assert_eq!(bitmap_size(640, 480, 1024), Some((640, 480)));
    assert_eq!(bitmap_size(10000, 10000, 96), Some((96, 96)));
    for (w, h, limit) in [
        (0, 2, 96),
        (2, 0, 96),
        (32769, 1, 1),
        (1, 32769, 1),
        (10001, 10000, 256),
        (u32::MAX, u32::MAX, 1),
        (512, 512, 4097),
        (8, 8, 0),
        (1, 1, -1),
    ] {
        assert!(bitmap_size(w, h, limit).is_none());
    }
}

fn read_bitmap(
    factory: &Com<IWICImagingFactory>,
    decoder: &Com<IWICBitmapDecoder>,
    limit: i32,
) -> Option<DecodedPicture> {
    if !(1..=4096).contains(&limit) {
        return None;
    }
    let factory = factory.ptr();
    let decoder = decoder.ptr();
    let mut frame = null_mut();
    // SAFETY: the decoder lends its first frame as a new COM reference.
    if unsafe { ((*(*decoder).lpVtbl).GetFrame)(decoder, 0, &mut frame) } < 0 {
        return None;
    }
    let frame = unsafe { Com::from_raw(frame) }?;
    let (mut width, mut height) = (0, 0);
    // SAFETY: GetSize writes two independent UINT outputs.
    if unsafe { ((*(*frame.ptr()).lpVtbl).GetSize)(frame.ptr(), &mut width, &mut height) } < 0 {
        return None;
    }
    let (w, h) = bitmap_size(width, height, limit)?;
    let mut source = frame.ptr().cast::<IWICBitmapSource>();
    let scaler;
    if (w, h) != (width, height) {
        let mut raw = null_mut();
        // SAFETY: the factory owns the vtable and writes a single
        // reference. The frame implements IWICBitmapSource and stays live
        // until after the scaler and converter have been dropped.
        if unsafe { ((*(*factory).lpVtbl).CreateBitmapScaler)(factory, &mut raw) } < 0 {
            return None;
        }
        scaler = unsafe { Com::from_raw(raw) }?;
        if unsafe {
            ((*(*raw).lpVtbl).Initialize)(raw, source, w, h, WICBitmapInterpolationModeFant)
        } < 0
        {
            return None;
        }
        source = scaler.ptr().cast();
    }
    let mut converter = null_mut();
    // SAFETY: the selected frame or scaler implements IWICBitmapSource.
    // No palette is borrowed and all owners survive the final copy.
    if unsafe { ((*(*factory).lpVtbl).CreateFormatConverter)(factory, &mut converter) } < 0 {
        return None;
    }
    let converter = unsafe { Com::from_raw(converter) }?;
    let conv = converter.ptr();
    if unsafe {
        ((*(*conv).lpVtbl).Initialize)(
            conv,
            source,
            &raw const GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            null_mut(),
            0.,
            WICBitmapPaletteTypeCustom,
        )
    } < 0
    {
        return None;
    }
    let mut picture = DecodedPicture::blank(w as i32, h as i32)?;
    let stride = w.checked_mul(4)?;
    let capacity = u32::try_from(std::mem::size_of_val(picture.pixels.as_slice())).ok()?;
    if stride.checked_mul(h)? != capacity {
        return None;
    }
    // SAFETY: the converter's full BGRA image fits this exact output slice.
    let status = unsafe {
        ((*(*conv).lpVtbl).CopyPixels)(
            conv,
            null_mut(),
            stride,
            capacity,
            picture.pixels.as_mut_ptr().cast(),
        )
    };
    (status >= 0).then_some(picture)
}

/// Windows' base64 data URLs use standard padding and no line breaks.
pub(crate) fn data_url(prefix: &[u8], bytes: &[u8]) -> Option<std::ffi::CString> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if bytes.is_empty() || bytes.len() > 12 * 1024 * 1024 {
        return None;
    }
    let mut url = Vec::new();
    let capacity = prefix
        .len()
        .checked_add(bytes.len().div_ceil(3) * 4)?
        .checked_add(1)?;
    url.try_reserve_exact(capacity).ok()?;
    url.extend_from_slice(prefix);
    for group in bytes.chunks(3) {
        let [a, b, c] = [
            group[0],
            group.get(1).copied().unwrap_or(0),
            group.get(2).copied().unwrap_or(0),
        ];
        url.push(ALPHABET[usize::from(a >> 2)]);
        url.push(ALPHABET[usize::from(((a & 3) << 4) | (b >> 4))]);
        url.push(if group.len() >= 2 {
            ALPHABET[usize::from(((b & 15) << 2) | (c >> 6))]
        } else {
            b'='
        });
        url.push(if group.len() == 3 {
            ALPHABET[usize::from(c & 63)]
        } else {
            b'='
        });
    }
    std::ffi::CString::new(url).ok()
}

fn embed_bytes(mut picture: PlanEdit<'_>, data: &[u8], prefix: &[u8]) -> bool {
    let Some(url) = data_url(prefix, data) else {
        return false;
    };
    if picture.view().is_null() {
        return false;
    }
    picture.set_text(c"dataUrl", &url);
    true
}

fn image_prefix(jpeg: bool) -> &'static [u8] {
    if jpeg {
        b"data:image/jpeg;base64,"
    } else {
        b"data:image/png;base64,"
    }
}

pub(crate) fn embed_jpeg_bytes(picture: PlanEdit<'_>, data: &[u8]) -> bool {
    (1..=8 * 1024 * 1024).contains(&data.len()) && embed_bytes(picture, data, image_prefix(true))
}

/// # Safety
/// The picture must be writable and data readable for the supplied length.
/// Input bytes can be part of the existing picture.
#[no_mangle]
pub unsafe extern "C" fn set_picture_bytes(
    picture: *mut Json,
    data: *mut u8,
    bytes: u32,
    jpeg: bool,
) -> bool {
    if picture.is_null() || data.is_null() || !(1..=8 * 1024 * 1024).contains(&bytes) {
        return false;
    }
    // Copy the bytes first. A caller can pass the old value from the same
    // picture as input, so no slice into it may survive replacing dataUrl.
    let Some(url) = data_url(
        image_prefix(jpeg),
        std::slice::from_raw_parts(data, bytes as usize),
    ) else {
        return false;
    };
    PlanEdit::from_raw(picture).set_text(c"dataUrl", &url);
    true
}

fn embed_picture(
    picture: PlanEdit<'_>,
    factory: &Com<IWICImagingFactory>,
    spec: ImageSpec,
    source: &mut impl RowSource,
) -> bool {
    let Some(mut stream) = EncodedStream::create(factory.lend(), spec, source) else {
        return false;
    };
    let Some(data) = stream.lock() else {
        return false;
    };
    if data.len > 6 * 1024 * 1024 {
        return false;
    }
    embed_bytes(
        picture,
        data.bytes(),
        image_prefix(spec.format == Format::Jpeg),
    )
}

fn embed_jpeg(picture: PlanEdit<'_>, mut spec: ImageSpec, rows: &mut impl RowSource) -> bool {
    if spec.width > 4096 || spec.height > 4096 || picture.view().is_null() {
        return false;
    }
    let Some(_apartment) = ComApartment::try_single_threaded() else {
        return false;
    };
    // SAFETY: the apartment outlives all references created here.
    let Some(factory) = (unsafe { imaging_factory() }) else {
        return false;
    };
    spec.format = Format::Jpeg;
    spec.quality = 88.;
    embed_picture(picture, &factory, spec, rows)
}

pub(crate) fn jpeg_pixels(picture: PlanEdit<'_>, pixels: &[u32], width: i32, height: i32) -> bool {
    let Some(spec) = ImageSpec::new(width, height, PlanRef::empty()) else {
        return false;
    };
    let Some(mut rows) = MemoryRows::new(bgra_bytes(pixels), width, height) else {
        return false;
    };
    embed_jpeg(picture, spec, &mut rows)
}

#[no_mangle]
pub unsafe extern "C" fn picture_jpeg(picture: *mut Json, pixels: *mut u8, w: i32, h: i32) -> bool {
    if picture.is_null() || w > 4096 || h > 4096 {
        return false;
    }
    let Some(spec) = ImageSpec::new(w, h, PlanRef::empty()) else {
        return false;
    };
    let Some(mut rows) = spec.native(pixels) else {
        return false;
    };
    embed_jpeg(PlanEdit::from_raw(picture), spec, &mut rows)
}

/// Inspect and decode from one read-only stream. The shell denies writers
/// while this handle is open, including between the size and codec calls.
pub(crate) struct PictureInput<'a> {
    source: Com<IStream>,
    _factory: std::marker::PhantomData<&'a Com<IWICImagingFactory>>,
}

impl<'a> PictureInput<'a> {
    pub(crate) fn open(
        path: &DrawingPath,
        max_bytes: usize,
        _factory: &ComRef<'a, IWICImagingFactory>,
    ) -> Option<Self> {
        if path.is_empty() {
            return None;
        }
        let mut source = null_mut();
        // SAFETY: DrawingPath owns its terminator, and the shell writes
        // one stream reference for the lifetime of the borrowed apartment.
        if unsafe { SHCreateStreamOnFileEx(path.as_ptr(), 32, 0, 0, null_mut(), &mut source) } < 0 {
            return None;
        }
        let source = unsafe { Com::from_raw(source) }?;
        let p = source.ptr();
        let mut stat = std::mem::MaybeUninit::<tagSTATSTG>::uninit();
        // SAFETY: Stat fills STATSTG on success. NONAME suppresses the
        // allocated string. Only the initialized file size is read.
        if unsafe { ((*(*p).lpVtbl).Stat)(p, stat.as_mut_ptr(), STATFLAG_NONAME as u32) } < 0 {
            return None;
        }
        let bytes = unsafe { (*stat.as_ptr()).cbSize.QuadPart };
        if !(1..=max_bytes as u64).contains(&bytes) {
            return None;
        }
        Some(Self {
            source,
            _factory: std::marker::PhantomData,
        })
    }

    pub(crate) fn source(&mut self) -> &mut Com<IStream> {
        &mut self.source
    }

    fn decode(&mut self, factory: &Com<IWICImagingFactory>, limit: i32) -> Option<DecodedPicture> {
        let mut decoder = null_mut();
        let f = factory.ptr();
        // SAFETY: the factory, shared apartment and open input survive
        // both metadata inspection and the last frame read.
        if unsafe {
            ((*(*f).lpVtbl).CreateDecoderFromStream)(
                f,
                self.source.ptr(),
                null_mut(),
                WICDecodeMetadataCacheOnDemand,
                &mut decoder,
            )
        } < 0
        {
            return None;
        }
        let decoder = unsafe { Com::from_raw(decoder) }?;
        read_bitmap(factory, &decoder, limit)
    }
}

fn picture_name_from_file(path: &[u16], fallback: &'static std::ffi::CStr) -> std::ffi::CString {
    std::ffi::CString::new(String::from_utf16_lossy(path))
        .ok()
        .filter(|s| s.as_bytes().len() < 1024)
        .unwrap_or_else(|| fallback.to_owned())
}

/// The file, codec and all drawing resources are released before the
/// caller installs the completed image in an editor or a pending draft.
pub(crate) fn picture_from_file(
    path: &DrawingPath,
    limit: i32,
    average: bool,
) -> Option<(json::Owned, u32)> {
    read_picture(path, limit, average, false)
}

/// Pictures without transparency become JPEG images, which take much less
/// room in a plan when a whole project is imported.
pub(crate) fn compact_picture_from_file(
    path: &DrawingPath,
    limit: i32,
) -> Option<(json::Owned, u32)> {
    read_picture(path, limit, true, true)
}

fn read_picture(
    path: &DrawingPath,
    limit: i32,
    average: bool,
    compact: bool,
) -> Option<(json::Owned, u32)> {
    if path.is_empty() || !(1..=4096).contains(&limit) {
        return None;
    }
    let _apartment = ComApartment::try_single_threaded()?;
    // SAFETY: the apartment guard outlives the factory and all children.
    let factory = unsafe { imaging_factory() }?;
    let image = if path.has_extension(".svg") {
        svg_pixels(factory.lend(), path, limit)?
    } else {
        PictureInput::open(path, 64 * 1024 * 1024, &factory.lend())?.decode(&factory, limit)?
    };
    let (w, h) = (image.width, image.height);
    let mut spec = ImageSpec::new(w, h, PlanRef::empty())?;
    spec.alpha = true;
    if compact && image.pixels.iter().all(|&pixel| pixel >> 24 == 255) {
        (spec.alpha, spec.format, spec.quality) = (false, Format::Jpeg, 85.);
    }
    let mut rows = MemoryRows::new(bgra_bytes(&image.pixels), w, h)?;
    let mut data = json::Owned::empty_object();
    if !embed_picture(data.edit(), &factory, spec, &mut rows) {
        return None;
    }
    let name = picture_name_from_file(crate::files::path_leaf(path.units()), c"Imported image");
    let mut info = data.edit();
    info.set_text(c"name", &name);
    info.set_number(c"width", f64::from(w));
    info.set_number(c"height", f64::from(h));
    Some((data, if average { image.average() } else { 0 }))
}

/// # Safety
/// Supply a terminated path and an exclusive live picture object. The
/// optional color output must be writable and distinct from that object.
#[no_mangle]
pub unsafe extern "C" fn import_picture(
    path: *mut u16,
    picture: *mut Json,
    limit: i32,
    average: *mut u32,
) -> bool {
    if picture.is_null() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let Some((image, color)) = picture_from_file(&path, limit, !average.is_null()) else {
        return false;
    };
    // SAFETY: the caller lends its output only for the final commit.
    let mut target = unsafe { PlanEdit::from_raw(picture) };
    if target.view().kind() != OBJECT {
        return false;
    }
    target.merge(image);
    if !average.is_null() {
        unsafe {
            average.write(color);
        }
    }
    true
}

fn image_bytes(data: &[u8], hdr: bool) -> Option<Vec<u8>> {
    let start = if hdr {
        &b"data:"[..]
    } else {
        &b"data:image/"[..]
    };
    if !data.starts_with(start) {
        return None;
    }
    let marker = data
        .windows(8)
        .take(73)
        .position(|bytes| bytes == b";base64,")?;
    let encoded = &data[marker + 8..];
    if encoded.is_empty() || encoded.len() > 16 * 1024 * 1024 {
        return None;
    }
    let mut size = 0;
    let input = encoded.as_ptr().cast::<i8>().cast_mut();
    // SAFETY: CryptStringToBinaryA takes an explicit input byte count and
    // treats it as read-only. Query the size, then supply that exact capacity.
    if unsafe {
        CryptStringToBinaryA(
            input,
            encoded.len() as u32,
            1,
            null_mut(),
            &mut size,
            null_mut(),
            null_mut(),
        )
    } == 0
        || size == 0
    {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size as usize).ok()?;
    bytes.resize(size as usize, 0);
    if unsafe {
        CryptStringToBinaryA(
            input,
            encoded.len() as u32,
            1,
            bytes.as_mut_ptr(),
            &mut size,
            null_mut(),
            null_mut(),
        )
    } == 0
    {
        return None;
    }
    bytes.truncate(size as usize);
    Some(bytes)
}

fn decode_url(url: &[u8], limit: i32) -> Option<DecodedPicture> {
    let mut data = image_bytes(url, false)?;
    let _apartment = ComApartment::try_single_threaded()?;
    // SAFETY: owned COM interfaces are dropped in reverse order. WIC's
    // in-memory stream and its decoder both die before their backing bytes.
    unsafe {
        let factory = imaging_factory()?;
        let mut stream = null_mut();
        if ((*(*factory.ptr()).lpVtbl).CreateStream)(factory.ptr(), &mut stream) < 0 {
            return None;
        }
        let stream = Com::from_raw(stream)?;
        if ((*(*stream.ptr()).lpVtbl).InitializeFromMemory)(
            stream.ptr(),
            data.as_mut_ptr(),
            data.len() as u32,
        ) < 0
        {
            return None;
        }
        let mut decoder = null_mut();
        if ((*(*factory.ptr()).lpVtbl).CreateDecoderFromStream)(
            factory.ptr(),
            stream.ptr().cast(),
            null_mut(),
            WICDecodeMetadataCacheOnDemand,
            &mut decoder,
        ) < 0
        {
            return None;
        }
        let decoder = Com::from_raw(decoder)?;
        read_bitmap(&factory, &decoder, limit)
    }
}

pub(crate) fn decode_asset(picture: PlanRef<'_>, limit: i32) -> Option<DecodedPicture> {
    decode_url(picture.text(c"dataUrl").to_bytes(), limit)
}

/// # Safety
/// The picture must be a live JSON tree and the distinct result pointers
/// must be writable. The C caller owns a successful pixel allocation.
#[no_mangle]
pub unsafe extern "C" fn decode_picture(
    picture: *mut Json,
    limit: i32,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    if pixels.is_null() || width.is_null() || height.is_null() {
        return false;
    }
    unsafe {
        pixels.write(null_mut());
        width.write(0);
        height.write(0);
    }
    let Some(image) = decode_asset(unsafe { PlanRef::from_raw(picture) }, limit) else {
        return false;
    };
    unsafe { image.write_native(pixels, width, height) }
}

use std::rc::Rc;

#[derive(Clone, Copy)]
struct TileKey {
    hash: u64,
    u: V,
    axis: V,
    mono: bool,
}

impl TileKey {
    fn matches(self, other: Self) -> bool {
        self.hash == other.hash
            && self.mono == other.mono
            && dist(self.u, other.u) < 1e-8
            && dist(self.axis, other.axis) < 1e-8
    }
    fn dimensions(self, w: usize, h: usize) -> (usize, usize) {
        let width = fabs(self.u.x) + fabs(self.axis.x);
        let height = fabs(self.u.y) + fabs(self.axis.y);
        let density = fmin(
            2048. / fmax(width, height),
            fmax(w as f64 / length(self.u), h as f64 / length(self.axis)),
        );
        let pixels = |size: f64| clamp(round(size * density), 1., 2048.) as usize;
        (pixels(width), pixels(height))
    }
}

struct PictureTile {
    key: TileKey,
    width: i32,
    height: i32,
    bitmap: Option<OwnedBitmap>,
}

// GDI objects stay on the drawing thread. Never hold a cache borrow during
// decoding or drawing, since a Windows callback can reenter the editor.
thread_local! {
    static TILES: std::cell::RefCell<Vec<Rc<PictureTile>>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn clear_plan_pictures() {
    TILES.with_borrow_mut(Vec::clear);
}

fn reserve_tile(tiles: &mut Vec<Rc<PictureTile>>, bytes: usize) {
    let mut total = bytes;
    tiles.truncate(31);
    let keep = tiles
        .iter()
        .take_while(|tile| {
            total += tile.width as usize * tile.height as usize * 4;
            total <= 32 * 1024 * 1024
        })
        .count();
    tiles.truncate(keep);
}

fn cache_tile(tile: PictureTile) -> Rc<PictureTile> {
    let tile = Rc::new(tile);
    TILES.with_borrow_mut(|tiles| {
        reserve_tile(tiles, tile.width as usize * tile.height as usize * 4);
        tiles.insert(0, tile.clone());
    });
    tile
}

struct Picture<'a> {
    pixels: &'a [[u8; 4]],
    w: usize,
    h: usize,
}

impl Picture<'_> {
    fn color(&self, x: f64, y: f64, mono: bool) -> [u8; 4] {
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            return [0; 4];
        }
        let x = clamp(x * self.w as f64 - 0.5, 0., (self.w - 1) as f64);
        let y = clamp(y * self.h as f64 - 0.5, 0., (self.h - 1) as f64);
        let (ix, iy) = (x as usize, y as usize);
        let (dx, dy) = (
            usize::from(ix + 1 < self.w),
            if iy + 1 < self.h { self.w } else { 0 },
        );
        let i = iy * self.w + ix;
        let row = |j: usize, k: usize| {
            interpolate(
                self.pixels[j][k] as f64,
                self.pixels[j + dx][k] as f64,
                x - ix as f64,
            )
        };
        let mut pixel = std::array::from_fn(|k| {
            (interpolate(row(i, k), row(i + dy, k), y - iy as f64) + 0.5) as u8
        });
        if mono {
            let [b, g, r, _] = pixel.map(u32::from);
            pixel[..3].fill(((29 * b + 150 * g + 77 * r + 128) >> 8) as u8);
        }
        pixel
    }

    fn render(&self, key: TileKey, tw: usize, th: usize, out: &mut [u32]) {
        let TileKey { u, axis, mono, .. } = key;
        if !mono
            && tw == self.w
            && th == self.h
            && u.x > 0.
            && axis.y > 0.
            && fabs(u.y) + fabs(axis.x) < 1e-12
        {
            for (target, &source) in out.iter_mut().zip(self.pixels) {
                *target = u32::from_le_bytes(source);
            }
            return;
        }
        let det = cross(u, axis);
        let x0 = fmin(u.x, 0.) + fmin(axis.x, 0.);
        let y0 = fmin(u.y, 0.) + fmin(axis.y, 0.);
        let width = fabs(u.x) + fabs(axis.x);
        let height = fabs(u.y) + fabs(axis.y);
        for (i, row) in out.chunks_exact_mut(tw).enumerate() {
            let mut p = v(
                x0 + 0.5 * width / tw as f64,
                y0 + (i as f64 + 0.5) * height / th as f64,
            );
            for pixel in row {
                *pixel =
                    u32::from_le_bytes(self.color(cross(p, axis) / det, cross(u, p) / det, mono));
                p.x += width / tw as f64;
            }
        }
    }
}

fn premultiply(pixels: &mut [[u8; 4]]) {
    for [b, g, r, a] in pixels {
        if *a != 255 {
            for c in [b, g, r] {
                *c = ((u32::from(*c) * u32::from(*a) + 127) / 255) as u8;
            }
        }
    }
}

fn picture_tile(picture: PlanRef<'_>, u: V, axis: V, mono: bool) -> Option<Rc<PictureTile>> {
    let key = TileKey {
        hash: picture.field(c"dataUrl").stamp(0),
        u,
        axis,
        mono,
    };
    if let Some(found) = TILES.with_borrow_mut(|tiles| {
        let i = tiles.iter().position(|t| t.key.matches(key))?;
        tiles[..=i].rotate_right(1);
        Some(tiles[0].clone())
    }) {
        return Some(found);
    }
    let Some(mut decoded) = decode_asset(picture, 2048) else {
        cache_tile(PictureTile {
            key,
            width: 0,
            height: 0,
            bitmap: None,
        });
        return None;
    };
    let (w, h) = (decoded.width as usize, decoded.height as usize);
    let (tw, th) = key.dimensions(w, h);
    TILES.with_borrow_mut(|tiles| reserve_tile(tiles, tw * th * 4));
    let pixels = decoded.colors();
    premultiply(pixels);
    let image = Picture { pixels, w, h };
    let surface = MemorySurface::initialized(tw as i32, -(th as i32), |dst| {
        image.render(key, tw, th, dst)
    })?;
    Some(cache_tile(PictureTile {
        key,
        width: tw as i32,
        height: th as i32,
        bitmap: Some(surface.finish()),
    }))
}

#[cfg(test)]
mod picture_tests {
    use super::*;
    #[test]
    fn alpha_and_bilinear_sampling() {
        let mut cells = [
            [255, 0, 0, 128],
            [0, 0, 255, 255],
            [20, 20, 20, 0],
            [15, 25, 5, 255],
        ];
        premultiply(&mut cells);
        let picture = Picture {
            pixels: &cells,
            w: 2,
            h: 2,
        };
        assert_eq!(picture.color(0., 0., false), [128, 0, 0, 128]);
        assert_eq!(picture.color(0.5, 0.25, false), [64, 0, 128, 192]);
        assert_eq!(picture.color(0.25, 0.75, false), [0; 4]);
        assert_eq!(picture.color(0.75, 0., true), [77, 77, 77, 255]);
        assert_eq!(picture.color(1., 0., false), [0; 4]);
    }
    #[test]
    fn cache_obeys_both_limits() {
        let key = TileKey {
            hash: 0,
            u: v(1., 0.),
            axis: v(0., 1.),
            mono: false,
        };
        let entry = |width| {
            Rc::new(PictureTile {
                key,
                width,
                height: 2048,
                bitmap: None,
            })
        };
        let mut entries = vec![entry(2048); 2];
        let active = entries[1].clone();
        reserve_tile(&mut entries, 4);
        assert_eq!(entries.len(), 1);
        assert_eq!(active.width, 2048);
        let mut errors = vec![entry(0); 32];
        reserve_tile(&mut errors, 0);
        assert_eq!(errors.len(), 31);
    }
    #[test]
    fn distances_match_signed_remainder() {
        for period in [0.05, 0.5, 1., 2.75, 66., std::f64::consts::PI / 6.] {
            for i in -5000..5000 {
                let x = i as f64 / 17.;
                assert_eq!(distance_to_line(x, period), remainder(x, period).abs());
            }
        }
    }
}

/// # Safety
/// Borrow a valid picture tree and destination DC on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn draw_plan_picture(
    dc: *mut c_void,
    picture: *mut Json,
    a: V,
    b: V,
    d: V,
    mono: bool,
) -> bool {
    unsafe { paint_plan_picture(dc, PlanRef::from_raw(picture), a, b, d, mono) }
}

/// # Safety
/// The editor thread owns a live destination DC until the draw returns.
pub(crate) unsafe fn paint_plan_picture(
    dc: *mut c_void,
    picture: PlanRef<'_>,
    a: V,
    b: V,
    d: V,
    mono: bool,
) -> bool {
    if picture.is_null() || dc.is_null() {
        return false;
    }
    let u: V = sub(b, a);
    let axis: V = sub(d, a);
    let span: f64 = fmax(length(u), length(axis));
    if span < 0.01f64 || fabs(cross(u, axis)) < 1e-10f64 * span * span {
        return false;
    }
    let x0: f64 = a.x + fmin(0.0f64, u.x) + fmin(0.0f64, axis.x);
    let y0: f64 = a.y + fmin(0.0f64, u.y) + fmin(0.0f64, axis.y);
    let x1: f64 = x0 + fabs(u.x) + fabs(axis.x);
    let y1: f64 = y0 + fabs(u.y) + fabs(axis.y);
    let mut rect: tagRECT = tagRECT {
        left: clamp(round(x0), -8000000i32 as f64, 8000000.0f64) as i32,
        top: clamp(round(y0), -8000000i32 as f64, 8000000.0f64) as i32,
        right: clamp(round(x1), -8000000i32 as f64, 8000000.0f64) as i32,
        bottom: clamp(round(y1), -8000000i32 as f64, 8000000.0f64) as i32,
    };
    if rect.left == rect.right || rect.top == rect.bottom {
        return true;
    }
    // SAFETY: query the live DC while the rectangle remains on the stack.
    if unsafe { GetObjectType(dc) != 12u32 && RectVisible(dc, &raw mut rect) == 0 } {
        return true;
    }
    let Some(tile) = picture_tile(picture, mul(u, 1. / span), mul(axis, 1. / span), mono) else {
        return false;
    };
    let Some(surface) = tile.bitmap.as_ref().and_then(OwnedBitmap::source) else {
        return false;
    };
    let src = surface.dc();
    // SAFETY: the tile and selected bitmap source stay alive until the blend completes.
    unsafe {
        AlphaBlend(
            dc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            src,
            0,
            0,
            tile.width,
            tile.height,
            _BLENDFUNCTION {
                BlendOp: 0u8,
                BlendFlags: 0u8,
                SourceConstantAlpha: 255u8,
                AlphaFormat: 1u8,
            },
        ) != 0
    }
}

/* Texture coordinates are inches before rotation and repeat. A shared origin
keeps the bond aligned where two pieces of the same wall meet. */

fn frac(x: f64) -> f64 {
    return x - floor(x);
}

fn modulus(x: f64, period: f64) -> f64 {
    return frac(x / period) * period;
}

fn distance_to_line(x: f64, period: f64) -> f64 {
    let d = (x % period).abs();
    d.min(period - d)
}

fn material_component(item: PlanRef<'_>, key: &CStr, index: i32, default: f64) -> f64 {
    let part = item.field(key).at(index);
    if part.kind() == NUMBER {
        part.scalar_number()
    } else {
        default
    }
}

/// A generated pattern has its own lifetime. A custom pattern must also
/// remain editable without modifying the material or the active preview.
pub(crate) fn finish_pattern(material: PlanRef<'_>) -> json::Owned {
    let explicit = material.field(c"pattern");
    if !explicit.text(c"type").is_empty() {
        if let Some(copy) = explicit.duplicate() {
            return copy;
        }
    }
    let mut result = json::Owned::empty_object();
    let mut pattern = result.edit();
    if let Some((kind, size, offset)) = crate::material_generator::line_pattern(material) {
        pattern.set_text(c"type", kind);
        pattern.set_number(c"width", round(size.x * 1000.) / 1000.);
        pattern.set_number(c"height", round(size.y * 1000.) / 1000.);
        if kind == c"grid-offset" {
            pattern.set_number(c"rowOffset", offset);
        }
        if material.num(c"angle") != 0. {
            pattern.set_number(c"angle", material.num(c"angle"));
        }
        if (0..2).any(|i| material_component(material, c"offset", i, 0.) != 0.) {
            pattern.copy_field(material, c"offset");
        }
        return result;
    }
    let params = material.field(c"textureParams");
    let units = |key: &CStr, fallback: f64| clamp(round(params.number(key, fallback)), 1., 1024.);
    let tw = material_component(material, c"tile", 0, 48.);
    let th = material_component(material, c"tile", 1, 48.);
    let mut angle = material.num(c"angle");
    let key = material.text(c"texture").to_bytes();
    let (kind, w, h) = match key {
        b"brick" => (
            if params.is(c"bond", c"stack") {
                c"grid"
            } else {
                c"brick"
            },
            tw / units(c"cols", 4.),
            th / units(c"courses", 12.),
        ),
        b"subway" | b"pavers" if key == b"subway" || !params.is(c"pattern", c"herringbone") => {
            (c"brick", tw / units(c"cols", 4.), th / units(c"rows", 8.))
        }
        b"tile-grid" | b"checker" => (c"tile", tw / units(c"cols", 2.), th / units(c"rows", 2.)),
        b"hex-tile" | b"penny-tile" => (c"tile", tw / 4., th / 4.),
        b"ashlar" | b"ledgestone" => {
            let ash = key == b"ashlar";
            let h = th / units(c"courses", if ash { 6. } else { 20. });
            pattern.set_number(c"rowOffset", if ash { 0.5 } else { 0.37 });
            (c"grid-offset", h * if ash { 2.2 } else { 7. }, h)
        }
        b"fieldstone" => {
            let size = tw / units(c"cells", 6.);
            (c"stone", size, size)
        }
        b"shingles" | b"slate" | b"cedar-shake" => {
            let columns = match key {
                b"shingles" => units(c"tabs", 3.),
                b"slate" => units(c"cols", 4.),
                _ => 6.,
            };
            (c"shingles", tw / columns, th / units(c"rows", 8.))
        }
        b"barrel-tile" => (c"grid", tw / units(c"cols", 6.), th / units(c"rows", 5.)),
        b"standing-seam" | b"board-batten" => {
            let width = tw
                / units(
                    if key == b"standing-seam" {
                        c"panels"
                    } else {
                        c"battens"
                    },
                    3.,
                );
            angle = modulus(angle + 90., 360.);
            (c"lines", width, width)
        }
        b"lap-siding" | b"log" => {
            let size = th
                / if key == b"log" {
                    units(c"rows", 6.)
                } else {
                    units(c"boards", 8.)
                };
            (c"siding", size, size)
        }
        b"wood-planks" => {
            pattern.set_number(c"rowOffset", 0.37);
            (
                c"grid-offset",
                tw / 2.,
                th / units(c"planks", units(c"rows", 16.)),
            )
        }
        b"pavers" | b"herringbone" => {
            let h = th / (units(c"rows", 8.) * sqrt(2.));
            (
                c"herringbone",
                h * if key == b"pavers" {
                    2.
                } else {
                    units(c"ratio", 4.)
                },
                h,
            )
        }
        b"concrete" | b"broom" | b"stucco" | b"asphalt" | b"terrazzo" => (c"concrete", 6., 6.),
        b"gravel" | b"soil" => (c"sand", 3., 3.),
        _ => (c"none", 12., 12.),
    };
    pattern.set_text(c"type", kind);
    pattern.set_number(c"width", round(w * 1000.) / 1000.);
    pattern.set_number(c"height", round(h * 1000.) / 1000.);
    if kind != c"none" {
        if angle != 0. {
            pattern.set_number(c"angle", angle);
        }
        if (0..2).any(|i| material_component(material, c"offset", i, 0.) != 0.) {
            pattern.copy_field(material, c"offset");
        }
    }
    result
}

/// # Safety
/// The optional material is readable. The caller owns the returned pattern.
#[no_mangle]
pub unsafe extern "C" fn material_pattern(m: *mut Json) -> *mut Json {
    finish_pattern(unsafe { PlanRef::from_raw(m) }).into_raw()
}

#[no_mangle]
pub extern "C" fn hash3(x: i32, y: i32, seed: u32) -> f64 {
    let mut h = (x as u32).wrapping_mul(668265261)
        ^ (y as u32).wrapping_mul(374761393)
        ^ seed.wrapping_add(1013904242).wrapping_mul(2654435761);
    h = (h ^ (h >> 15)).wrapping_mul(2246822507);
    h = (h ^ (h >> 13)).wrapping_mul(3266489909);
    f64::from(h ^ (h >> 16)) / 4294967296.0
}

fn wrap_index(i: i32, d: i32) -> i32 {
    let j: i32 = i % d;
    return if j < 0 { (j + d) } else { j };
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Cell {
    pub point: V,
    pub edge: f64,
    pub r: f64,
}
fn sample_cells(u: f64, t: f64, cols: i32, rows: i32, seed: u32, jitter: f64) -> Cell {
    let x: f64 = frac(u) * (cols as f64);
    let y: f64 = frac(t) * (rows as f64);
    let mut best: f64 = f64::INFINITY;
    let mut b: i32 = 0;
    let mut k: i32 = 0;
    let mut offset: [V; 9] = [V::default(); 9];
    let mut result: Cell = Cell::default();
    {
        let mut j: i32 = (y as i32) - 1;
        while (j <= (y as i32) + 1) {
            {
                let mut i: i32 = (x as i32) - 1;
                while (i <= (x as i32) + 1) {
                    {
                        let a: i32 = wrap_index(i, cols);
                        let c: i32 = wrap_index(j, rows);
                        let delta: V = v(
                            x - (i as f64) - 0.5f64 - (hash3(a, c, seed) - 0.5f64) * jitter,
                            y - (j as f64)
                                - 0.5f64
                                - (hash3(a, c, seed.wrapping_add(1)) - 0.5f64) * jitter,
                        );
                        let d: f64 = dot(delta, delta);
                        offset[k as usize] = delta;
                        if d < best {
                            best = d;
                            b = k;
                            result.r = hash3(a, c, seed.wrapping_add(2));
                            result.point = delta;
                        }
                        k += 1;
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
    result.edge = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < k {
            if i != b {
                let len: f64 = dist(offset[i as usize], offset[b as usize]);
                if len > 1e-10f64 {
                    result.edge = fmin(
                        result.edge,
                        (dot(offset[i as usize], offset[i as usize]) - best) / (2.0f64 * len),
                    );
                }
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub extern "C" fn herringbone(x: f64, y: f64, mut rows: i32, ratio: i32) -> Plank {
    rows = (((rows + ratio) - 1) / ratio) * ratio;
    let w: f64 = 1.0f64 / ((rows as f64) * sqrt(2.0f64));
    let l: f64 = w * (ratio as f64);
    let a: f64 = (x + y) / sqrt(2.0f64);
    let b: f64 = (y - x) / sqrt(2.0f64);
    let m0: i32 = floor(((a - b) + w + l) / (2.0f64 * l)) as i32;
    let bands: i32 = rows / ratio;
    let tries: [i32; 4] = [0, -1i32, 1, -2i32];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let m: i32 = m0 + tries[i as usize];
                {
                    let mut flip: i32 = 0;
                    while flip < 2 {
                        {
                            let mut s: f64 = if flip != 0 {
                                ((b + (m as f64) * l) - w)
                            } else {
                                (a - (m as f64) * l)
                            };
                            let mut t: f64 = if flip != 0 {
                                (a - (m as f64) * l)
                            } else {
                                (b + (m as f64) * l)
                            };
                            let row: i32 = floor(t / w) as i32;
                            s -= (row as f64) * w;
                            t -= (row as f64) * w;
                            if s >= 0.0f64 && s < l {
                                return Plank {
                                    along: s / l,
                                    across: t / w,
                                    edge: fmin(fmin(s, l - s), fmin(t, w - t)),
                                    board: (wrap_index(row, rows) * bands + wrap_index(m, bands))
                                        * 2
                                        + flip,
                                };
                            }
                        }
                        flip += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return Plank::default();
}

#[derive(Copy, Clone)]
struct Pattern<'a> {
    kind: &'a [u8],
    tile: V,
    w: f64,
    h: f64,
    shift: f64,
    ratio: i32,
}

fn pattern_info(pat: PlanRef<'_>) -> Pattern<'_> {
    let kind = pat.text(c"type").to_bytes();
    let w = clamp(pat.number(c"width", 12.), 0.05, 10000.);
    let h = clamp(pat.number(c"height", 12.), 0.05, 10000.);
    let mut shift = pat.number(c"rowOffset", 0.5);
    let ratio = clamp(round(w / h), 1., 12.) as i32;
    let square = |side| v(side, side);
    let tile = match kind {
        b"lines" | b"crosshatch" | b"siding" => square(w),
        b"brick" | b"grid-offset" => v(w, h * 2.),
        b"shingles" => v(w, h * 3.),
        b"grid-step" => {
            let step = frac(pat.number(c"rowOffset", 0.25));
            let n = if step < 1e-6 {
                1.
            } else {
                clamp(round(1. / step), 1., 24.)
            };
            shift = 1. / n;
            v(w, h * n)
        }
        b"herringbone" => square(ratio as f64 * h * sqrt(2.)),
        b"stone" => square(4. * w),
        b"concrete" => square(8. * w),
        b"sand" => square(6. * w),
        _ => v(w, h),
    };
    Pattern {
        kind,
        tile,
        w,
        h,
        shift,
        ratio,
    }
}

fn line_distance(a: Pattern<'_>, pos: V) -> f64 {
    let mut x: f64 = pos.x;
    let y: f64 = pos.y;
    let w: f64 = a.w;
    let h: f64 = a.h;
    if a.kind == b"none" {
        return f64::INFINITY;
    }
    if a.kind == b"lines" {
        return distance_to_line(y, w);
    }
    if a.kind == b"crosshatch" {
        return fmin(distance_to_line(x - y, w), distance_to_line(x + y, w)) / sqrt(2.0f64);
    }
    if a.kind == b"siding" {
        return fmin(
            distance_to_line(y, w),
            fabs(modulus(y, w) - fmin(0.75f64, w * 0.12f64)),
        );
    }
    let u: f64 = frac(x / a.tile.x);
    let t: f64 = frac(y / a.tile.y);
    if a.kind == b"herringbone" {
        return herringbone(u, t, a.ratio, a.ratio).edge * a.tile.x;
    }
    if a.kind == b"stone" {
        return sample_cells(u, t, 4, 4, 23u32, 0.9f64).edge * w;
    }
    if a.kind == b"sand" || a.kind == b"concrete" {
        let sand: bool = a.kind == b"sand";
        let n: i32 = if (sand as i32) != 0 { 12 } else { 8 };
        let c: Cell = sample_cells(
            u,
            t,
            n,
            n,
            (if (sand as i32) != 0 { 37 } else { 31 }) as u32,
            0.95f64,
        );
        let scale: f64 = a.tile.x / (n as f64);
        if sand {
            return if c.r < 0.8f64 {
                ((length(c.point) - 0.04f64 - c.r * 0.04f64) * scale)
            } else {
                f64::INFINITY
            };
        }
        if c.r < 0.4f64 {
            return (length(c.point) - 0.03f64 - c.r * 0.1f64) * scale;
        }
        let mut best: f64 = f64::INFINITY;
        if c.r < 0.75f64 {
            {
                let mut i: i32 = 0;
                while i < 3 {
                    {
                        let p: V = rotate(
                            v(0.2f64, 0.0f64),
                            c.r * 40.0f64 + (((i * 2) as f64) * 3.141592653589793f64) / 3.0f64,
                        );
                        let q: V = rotate(p, (2.0f64 * 3.141592653589793f64) / 3.0f64);
                        best = fmin(best, dist(c.point, closest(c.point, p, q)));
                    }
                    i += 1;
                }
            }
        }
        return best * scale;
    }
    let row: f64 = floor((t * a.tile.y) / h + 1e-12f64);
    if a.kind == b"brick" {
        x -= row * 0.5f64 * w;
    }
    if a.kind == b"grid-offset" || a.kind == b"grid-step" {
        x -= row * a.shift * w;
    }
    if a.kind == b"shingles" {
        x -= (row * w) / 3.0f64;
    }
    return fmin(distance_to_line(x, w), distance_to_line(y, h));
}

#[no_mangle]
pub unsafe extern "C" fn pattern_distance(pat: *mut Json, pos: V) -> f64 {
    return line_distance(pattern_info(PlanRef::from_raw(pat)), pos);
}

fn interpolate(a: f64, b: f64, t: f64) -> f64 {
    return a + (b - a) * t;
}

fn ease(t: f64) -> f64 {
    return t * t * (3.0f64 - 2.0f64 * t);
}

fn noise(u: f64, t: f64, w: i32, h: i32, seed: u32) -> f64 {
    let x: f64 = frac(u) * (w as f64);
    let y: f64 = frac(t) * (h as f64);
    let fx: f64 = ease(frac(x));
    let fy: f64 = ease(frac(y));
    let i: i32 = x as i32;
    let j: i32 = y as i32;
    let ii: i32 = (i + 1) % w;
    let jj: i32 = (j + 1) % h;
    return interpolate(
        interpolate(hash3(i, j, seed), hash3(ii, j, seed), fx),
        interpolate(hash3(i, jj, seed), hash3(ii, jj, seed), fx),
        fy,
    );
}

fn mix_rgba(a: u32, b: u32, t: f64) -> u32 {
    let weight: u32 = clamp(256.0f64 * t + 0.5f64, 0.0f64, 256.0f64) as u32;
    let other: u32 = 256u32 - weight;
    return ((((a & 16711935u32) * other + (b & 16711935u32) * weight) >> 8) & 16711935u32)
        | ((((a >> 8) & 16711935u32) * other + ((b >> 8) & 16711935u32) * weight) & 4278255360u32);
}

fn scale_color(c: u32, scale: f64) -> u32 {
    return (((clamp(((c & 255u32) as f64) * scale + 0.5f64, 0.0f64, 255.0f64) as u32)
        | ((clamp(
            (((c >> 8) & 255u32) as f64) * scale + 0.5f64,
            0.0f64,
            255.0f64,
        ) as u32)
            << 8))
        | ((clamp(
            (((c >> 16) & 255u32) as f64) * scale + 0.5f64,
            0.0f64,
            255.0f64,
        ) as u32)
            << 16));
}

#[derive(Clone, Copy)]
enum Motif {
    Artwork,
    Rug,
    Flame,
    Mesh,
}
struct Generator<'a> {
    kind: Motif,
    seed: u32,
    base: u32,
    style: &'a [u8],
    core: bool,
}

fn generator(m: PlanRef<'_>) -> Option<Generator<'_>> {
    let kind = match m.text(c"texture").to_bytes() {
        b"furn-art" => Motif::Artwork,
        b"furn-rug" => Motif::Rug,
        b"fx-flame" => Motif::Flame,
        b"chain-link" => Motif::Mesh,
        _ => return None,
    };
    let params = m.field(c"textureParams");
    let base = parse_color(m.text(c"color").to_bytes(), true)
        .or_else(|| parse_color(params.text(c"color").to_bytes(), true))
        .unwrap_or(14140594);
    Some(Generator {
        kind,
        base,
        style: params.text(c"style").to_bytes(),
        seed: clamp(params.num(c"seed"), -2147483647., 2147483647.) as i32 as u32,
        core: params.flag(c"core"),
    })
}

fn next_sample(seed: &mut u64) -> f64 {
    *seed = (*seed * 16807) % 2147483647;
    *seed as f64 / 2147483647.
}

fn art_pixel(g: &Generator<'_>, x: f64, y: f64) -> u32 {
    let mut seed: u64 = (if g.seed != 0 { g.seed } else { 7u32 }) as u64;
    if g.style == b"landscape" {
        let mut c: u32 = mix_rgba(10470361u32, 15916224u32, y / 300.0f64);
        if hypot(x - 360.0f64, y - 170.0f64) < 34.0f64 {
            c = mix_rgba(c, 16773330u32, 0.9f64);
        }
        let hills: [u32; 4] = [8231562u32, 6258536u32, 4679248u32, 3428413u32];
        {
            let mut i: i32 = 0;
            while i < 4 {
                if y > ((250 + i * 55) as f64)
                    - sin(x / ((70 + i * 25) as f64) + (i as f64) * 1.7f64) * ((30 - i * 4) as f64)
                    - noise(x / 512.0f64, 0.1f64, 32, 1, g.seed.wrapping_add(i as u32)) * 6.0f64
                {
                    c = hills[i as usize];
                }
                i += 1;
            }
        }
        return c;
    }
    if g.style == b"geometric" {
        let mut c: u32 = 15986662u32;
        let colors: [u32; 5] = [
            2046559u32,
            13129021u32,
            15902017u32,
            2792847u32,
            15328213u32,
        ];
        {
            let mut i: i32 = 0;
            'cycle2: while i < 9 {
                {
                    let dx: f64 = x - next_sample(&mut seed) * 400.0f64;
                    let dy: f64 = y - next_sample(&mut seed) * 400.0f64;
                    let s: f64 = 80.0f64 + next_sample(&mut seed) * 160.0f64;
                    if dx < 0.0f64 || dx > s || dy < 0.0f64 || dy > s {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let inside0: bool = ((if (i % 3) == 0 {
                        ((hypot(dx - s / 2.0f64, dy - s / 2.0f64) < s / 2.0f64) as i32)
                    } else {
                        (if (i % 3) == 1 {
                            ((dy <= s * 0.6f64) as i32)
                        } else {
                            ((fabs(dx - s / 2.0f64) < dy * 0.5f64) as i32)
                        })
                    }) != 0);
                    if inside0 {
                        c = colors[(i % 5) as usize];
                    }
                }
                i += 1;
            }
        }
        return c;
    }
    let colors: [u32; 6] = [
        14257779u32,
        4152948u32,
        13218428u32,
        9085851u32,
        3025704u32,
        15190453u32,
    ];
    let mut c: u32 = 15722973u32;
    {
        let mut i: i32 = 0;
        while i < 14 {
            {
                let alpha: f64 = 0.55f64 + next_sample(&mut seed) * 0.4f64;
                let k: i32 = (next_sample(&mut seed) * 6.0f64) as i32;
                let dx: f64 = x - next_sample(&mut seed) * 512.0f64;
                let dy: f64 = y - next_sample(&mut seed) * 512.0f64;
                let w: f64 = 40.0f64 + next_sample(&mut seed) * 140.0f64;
                let h: f64 = 20.0f64 + next_sample(&mut seed) * 90.0f64;
                let q: V = rotate(v(dx, dy), (-next_sample(&mut seed)) * 3.141592653589793f64);
                if (q.x * q.x) / (w * w) + (q.y * q.y) / (h * h) < 1.0f64 {
                    c = mix_rgba(c, colors[k as usize], alpha);
                }
            }
            i += 1;
        }
    }
    if x >= 40.0f64 && x <= 470.0f64 {
        let mut t: f64 = (x - 40.0f64) / 430.0f64;
        {
            let mut i: i32 = 0;
            while i < 3 {
                t -= ((((40.0f64 + 420.0f64 * t) - 60.0f64 * t * t) + 70.0f64 * t * t * t) - x)
                    / ((420.0f64 - 120.0f64 * t) + 210.0f64 * t * t);
                i += 1;
            }
        }
        let s: f64 = 1.0f64 - t;
        let y0: f64 = s * s * s * 420.0f64
            + 3.0f64 * t * s * s * 300.0f64
            + 3.0f64 * t * t * s * 480.0f64
            + t * t * t * 120.0f64;
        if fabs(y - y0) < 3.0f64 {
            return 3025704u32;
        }
    }
    return c;
}

fn rug_pixel(g: &Generator<'_>, x: f64, y: f64) -> u32 {
    let dx: f64 = x - 256.0f64;
    let dy: f64 = y - 256.0f64;
    let d: f64 = hypot(dx, dy);
    if g.style == b"round" {
        static RINGS: [u32; 7] = [
            6122098u32,
            14998731u32,
            10182218u32,
            14998731u32,
            8161926u32,
            15722454u32,
            10182218u32,
        ];
        let a: f64 = distance_to_line(atan2(dy, dx), 3.141592653589793f64 / 6.0f64);
        if hypot((d * cos(a) - 60.0f64) / 22.0f64, (d * sin(a)) / 9.0f64) < 1.0f64 {
            return 13212234u32;
        }
        return RINGS[(clamp((256.0f64 - d) / 34.0f64, 0.0f64, 6.0f64) as i32) as usize];
    }
    if g.style == b"modern" {
        static COLORS: [u32; 4] = [3885658u32, 12167308u32, 9280143u32, 3885658u32];
        {
            let mut i: i32 = 0;
            while i < 4 {
                if (y >= ((70 + i * 110) as f64)
                    && y < ((70 + i * 110 + (if (i % 2) != 0 { 18 } else { 42 })) as f64))
                {
                    return COLORS[i as usize];
                }
                i += 1;
            }
        }
        return 14275527u32;
    }
    if g.style == b"runner" {
        if fabs(dx) > 220.0f64 || fabs(dy) > 236.0f64 {
            return 7227964u32;
        }
        if fabs(dx) > 192.0f64 || fabs(dy) > 212.0f64 {
            return 14932163u32;
        }
        if fabs(dx) / 44.0f64 + distance_to_line(y - 90.0f64, 66.0f64) / 26.0f64 < 1.0f64 {
            return 13217146u32;
        }
        return 5201254u32;
    }
    let border: f64 = 256.0f64 - fmax(fabs(dx), fabs(dy));
    return ((if border < 22.0f64 {
        6253424
    } else {
        (if border < 40.0f64 {
            15261903
        } else {
            (if border < 52.0f64 {
                9394245
            } else {
                (if border < 62.0f64 {
                    15261903
                } else {
                    (if d < 60.0f64 {
                        8161926
                    } else {
                        (if fabs(dx) + fabs(dy) < 136.0f64 {
                            15261903
                        } else {
                            14273973
                        })
                    })
                })
            })
        })
    }) as u32);
}

fn flame_pixel(g: &Generator<'_>, x: f64, y: f64) -> u32 {
    let outer: [[f64; 3]; 7] = [
        [0.5f64, 0.9f64, 0.26f64],
        [0.3f64, 0.66f64, 0.2f64],
        [0.7f64, 0.72f64, 0.2f64],
        [0.4f64, 0.5f64, 0.16f64],
        [0.6f64, 0.44f64, 0.16f64],
        [0.16f64, 0.36f64, 0.12f64],
        [0.84f64, 0.4f64, 0.12f64],
    ];
    let inner: [[f64; 3]; 3] = [
        [0.5f64, 0.62f64, 0.3f64],
        [0.38f64, 0.4f64, 0.18f64],
        [0.62f64, 0.45f64, 0.18f64],
    ];
    let mut a: f64 = 0.0f64;
    let mut rgb: u32 = 0u32;
    let points: &[[f64; 3]] = if g.core { &inner } else { &outer };
    for pt0 in points {
        let f: f64 = (0.96f64 - y) / (pt0[1] - 0.01f64);
        if f < 0.0f64 || f >= 1.0f64 {
            {
                continue;
            }
        }
        let w: f64 = pt0[2]
            * sqrt(1.0f64 - f)
            * (0.15f64 + 0.75f64 * sin(pow(f, 0.6f64) * 3.141592653589793f64));
        let b: f64 = clamp(
            0.5f64 + (w - fabs(x - pt0[0] - f * pt0[2] * 0.12f64)) * 22.0f64,
            0.0f64,
            1.0f64,
        ) * (1.0f64 - f)
            * (if g.core { 0.9f64 } else { 0.75f64 });
        let c: u32 = if g.core {
            mix_rgba(16776422u32, 16750120u32, f)
        } else {
            mix_rgba(16761946u32, 14830098u32, f * 1.42f64)
        };
        if b > 0.0f64 {
            rgb = mix_rgba(rgb, c, b / (a + b));
            a += b;
        }
    }
    return (((clamp(a * 255.0f64, 0.0f64, 255.0f64) as u32) << 24) | rgb_times(rgb, g.base));
}

// Each triangle of an upright rectangular card spans the entire texture.

#[no_mangle]
pub extern "C" fn card_uv(p: V3, normal: V3, a: V3, b: V3, c: V3) -> V {
    let axis: V3 = V3 {
        x: normal.z,
        y: 0.0f64,
        z: -normal.x,
    };
    let q: [V3; 3] = [a, b, c];
    let mut left: f64 = f64::INFINITY;
    let mut right: f64 = -(1e+300f64 as f32) as f64;
    let mut low: f64 = f64::INFINITY;
    let mut high: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V3; 3]>() / size_of::<V3>()) as i32)) {
            {
                let x: f64 = dot3(q[i as usize], axis);
                left = fmin(left, x);
                right = fmax(right, x);
                low = fmin(low, q[i as usize].y);
                high = fmax(high, q[i as usize].y);
            }
            i += 1;
        }
    }
    return v(
        (dot3(p, axis) - left) / fmax(1e-08f64, right - left),
        (high - p.y) / fmax(1e-08f64, high - low),
    );
}

#[no_mangle]
pub unsafe extern "C" fn texture_uv(map: *mut MaterialMap, p: V3, normal: V3) -> V {
    // SAFETY: the caller passes a live map.
    map_uv(&*map, p, normal)
}

/// Projects a model point onto the map's tiled texture plane.
pub(crate) fn map_uv(map: &MaterialMap, p: V3, normal: V3) -> V {
    project_texture(map.offset, map.angle, map.tile, p, normal)
}

fn project_texture(offset: V, angle: f64, tile: V, p: V3, normal: V3) -> V {
    let mut pos: V = v(p.x, -p.z);
    if fabs(normal.y) < 0.9999f64 {
        let horizontal: V = unit(v(normal.z, -normal.x));
        let u: V3 = V3 {
            x: horizontal.x,
            y: 0.0f64,
            z: horizontal.y,
        };
        let up: V3 = normalized(normal3(normal, u));
        pos = v(dot3(u, p), dot3(up, p));
    }
    pos = rotate(sub(pos, offset), -angle);
    v(pos.x / tile.x, (-pos.y) / tile.y)
}

/// The texel grid of a map, row major. A map either has no buffer or one of
/// exactly `width * height` items, which holds for every map this crate fills.
struct Texels<'a, T> {
    data: &'a [T],
    w: i32,
    h: i32,
}

impl<'a, T: Copy> Texels<'a, T> {
    /// # Safety
    /// `data` must be null, or point to `w * h` initialized items which stay
    /// unchanged for `'a`.
    unsafe fn from_raw(data: *const T, w: i32, h: i32) -> Option<Self> {
        if data.is_null() || w < 1 || h < 1 {
            return None;
        }
        let len = (w as usize).checked_mul(h as usize)?;
        if len.checked_mul(size_of::<T>())? > isize::MAX as usize || !data.is_aligned() {
            return None;
        }
        Some(Self {
            // SAFETY: caller guarantees the allocation, and the byte count
            // and alignment are valid for this particular pixel type.
            data: unsafe { std::slice::from_raw_parts(data, len) },
            w,
            h,
        })
    }

    /// The four texels around `uv` (wrapping at the edges) and the blend
    /// weights between them. `uv` must be finite.
    fn quad(&self, uv: V) -> ([T; 4], f64, f64) {
        let (w, h) = (self.w, self.h);
        let x: f64 = frac(uv.x) * (w as f64) - 0.5f64;
        let y: f64 = frac(uv.y) * (h as f64) - 0.5f64;
        let i: i32 = wrap_index(floor(x) as i32, w);
        let j: i32 = wrap_index(floor(y) as i32, h);
        let ii: i32 = (i + 1) % w;
        let jj: i32 = (j + 1) % h;
        let at = |col: i32, row: i32| self.data[row as usize * w as usize + col as usize];
        (
            [at(i, j), at(ii, j), at(i, jj), at(ii, jj)],
            frac(x),
            frac(y),
        )
    }

    fn color(&self, uv: V) -> u32
    where
        T: Into<u32>,
    {
        let ([a, b, c, d], fx, fy) = self.quad(uv);
        mix_rgba(
            mix_rgba(a.into(), b.into(), fx),
            mix_rgba(c.into(), d.into(), fx),
            fy,
        )
    }

    fn height(&self, uv: V) -> f64
    where
        T: Into<f64>,
    {
        let ([a, b, c, d], fx, fy) = self.quad(uv);
        interpolate(
            interpolate(a.into(), b.into(), fx),
            interpolate(c.into(), d.into(), fx),
            fy,
        ) / 255.0f64
    }
}

fn luma(c: u32) -> f64 {
    (0.299f64 * (((c >> 16) & 255u32) as f64)
        + 0.587f64 * (((c >> 8) & 255u32) as f64)
        + 0.114f64 * ((c & 255u32) as f64))
        / 255.0f64
}

/// The immutable part of a prepared finish. Workers can borrow the two
/// pixel grids, but have no access to the editable definition or GL name.
pub(crate) struct MaterialSample<'a> {
    color: u32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) opacity: f64,
    pub(crate) glow: f64,
    pub(crate) light: u32,
    pub(crate) rough: f64,
    pub(crate) metal: f64,
    pub(crate) transmission: f64,
    pub(crate) flame: bool,
    pub(crate) bump: f64,
    tile: V,
    offset: V,
    pub(crate) angle: f64,
    pixels: Option<Texels<'a, u32>>,
    relief: Option<Texels<'a, u8>>,
    has_relief: bool,
}

impl<'a> MaterialSample<'a> {
    /// # Safety
    /// Both non-null buffers of a positive-sized map must be initialized
    /// for width * height elements and remain unchanged for the borrow.
    pub(crate) unsafe fn borrow(map: &'a MaterialMap) -> Self {
        // SAFETY: borrow the buffers only as long as the prepared map.
        let pixels = unsafe { Texels::from_raw(map.pixels, map.width, map.height) };
        let relief = unsafe { Texels::from_raw(map.relief, map.width, map.height) };
        Self {
            color: map.color,
            width: map.width,
            height: map.height,
            opacity: map.opacity,
            glow: map.glow,
            light: map.light,
            rough: map.rough,
            metal: map.metal,
            transmission: map.transmission,
            flame: map.flame,
            bump: map.bump,
            tile: map.tile,
            offset: map.offset,
            angle: map.angle,
            pixels,
            relief,
            has_relief: !map.relief.is_null(),
        }
    }

    pub(crate) fn has_pixels(&self) -> bool {
        self.pixels.is_some()
    }

    pub(crate) fn dib(&self) -> Option<Dib32<'a>> {
        let grid = self.pixels.as_ref()?;
        Dib32::top_down(grid.w, grid.h, grid.data)
    }

    pub(crate) fn uv(&self, p: V3, normal: V3) -> V {
        project_texture(self.offset, self.angle, self.tile, p, normal)
    }

    pub(crate) fn color(&self, uv: V) -> u32 {
        sample_color(self.pixels.as_ref(), self.color, uv)
    }

    pub(crate) fn height(&self, uv: V) -> f64 {
        if !self.has_relief {
            return luma(self.color(uv));
        }
        sample_height(self.relief.as_ref(), uv)
    }
}

fn sample_color(pixels: Option<&Texels<'_, u32>>, base: u32, uv: V) -> u32 {
    match pixels {
        Some(grid) if uv.x.is_finite() && uv.y.is_finite() => grid.color(uv),
        _ => base | 0xff000000,
    }
}

fn sample_height(relief: Option<&Texels<'_, u8>>, uv: V) -> f64 {
    match relief {
        Some(grid) if uv.x.is_finite() && uv.y.is_finite() => grid.height(uv),
        _ => 0.5,
    }
}

/// # Safety
/// The caller supplies a live map with null or width * height color pixels.
#[no_mangle]
pub unsafe extern "C" fn texture_color(map: *mut MaterialMap, uv: V) -> u32 {
    // SAFETY: this entry point only requires the color buffer.
    let Some(map) = (unsafe { map.as_ref() }) else {
        return 0xff000000;
    };
    let pixels = unsafe { Texels::from_raw(map.pixels, map.width, map.height) };
    sample_color(pixels.as_ref(), map.color, uv)
}

/// # Safety
/// Supply a live map with width * height relief values or, when relief
/// is absent, a color buffer as required by texture_color.
#[no_mangle]
pub unsafe extern "C" fn texture_height(m: *mut MaterialMap, uv: V) -> f64 {
    let Some(map) = (unsafe { m.as_ref() }) else {
        return 0.5;
    };
    // SAFETY: only the requested channel is accessed during the sample.
    if map.relief.is_null() {
        return luma(unsafe { texture_color(m, uv) });
    }
    let relief = unsafe { Texels::from_raw(map.relief, map.width, map.height) };
    sample_height(relief.as_ref(), uv)
}

enum Finish<'a> {
    Pattern(Pattern<'a>, f64, u32),
    Generated(Generator<'a>, u32),
}

fn paint_material(out: &mut [u32], side: usize, base: u32, finish: Finish<'_>) {
    let size = side as f64;
    for (y, row) in out.chunks_exact_mut(side).enumerate() {
        let t = (y as f64 + 0.5) / size;
        for (x, pixel) in row.iter_mut().enumerate() {
            let u = (x as f64 + 0.5) / size;
            let color = match &finish {
                Finish::Pattern(pat, weight, ink) => {
                    let d = line_distance(*pat, v(u * pat.tile.x, t * pat.tile.y));
                    let px = fmax(pat.tile.x, pat.tile.y) / size;
                    mix_rgba(base, *ink, 0.5 + (*weight - d) / px) | 0xff000000
                }
                Finish::Generated(g, tint) => match g.kind {
                    Motif::Artwork => {
                        rgb_times(art_pixel(g, u * 512., t * 512.), *tint) | 0xff000000
                    }
                    Motif::Rug => {
                        let rug = scale_color(
                            rug_pixel(g, u * 512., t * 512.),
                            1. + (hash3(x as i32, y as i32, 13) - 0.5) * 0.12,
                        );
                        rgb_times(rug, *tint) | 0xff000000
                    }
                    Motif::Mesh => {
                        let d = fmin(distance_to_line(u - t, 0.5), distance_to_line(u + t, 0.5));
                        let alpha = clamp(255. * (0.5 + (0.0276 - d) * size), 0., 255.) as u32;
                        (alpha << 24) | rgb_times(base, 15462124)
                    }
                    Motif::Flame => flame_pixel(g, u, t),
                },
            };
            *pixel = color;
        }
    }
}

/// Native MaterialMap consumers release both arrays with the CRT. Own
/// them here until every texel has been filled and both can be published.
pub(crate) struct TextureImage {
    colors: std::ptr::NonNull<u32>,
    relief: Option<std::ptr::NonNull<u8>>,
    width: i32,
    height: i32,
}

impl TextureImage {
    fn allocate(width: i32, height: i32, relief: bool) -> Option<Self> {
        if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
            return None;
        }
        let count = width as usize * height as usize;
        // SAFETY: count is at most 2048 squared. Zeroed storage is
        // initialized for both integer types and calloc supplies alignment.
        let colors = std::ptr::NonNull::new(unsafe { calloc(count, size_of::<u32>()) }.cast())?;
        let mut image = Self {
            colors,
            relief: None,
            width,
            height,
        };
        if relief {
            let values = std::ptr::NonNull::new(unsafe { calloc(count, 1) }.cast())?;
            image.relief = Some(values);
        }
        Some(image)
    }

    pub(crate) fn tile(side: i32) -> Option<Self> {
        Self::allocate(side, side, true)
    }

    pub(crate) fn sized(width: i32, height: i32) -> Option<Self> {
        Self::allocate(width, height, true)
    }

    /// Stretch a smaller relief picture over the color pixels. A missing or
    /// damaged one leaves the relief to follow the colors, as in any photo.
    fn add_relief(&mut self, source: &DecodedPicture) {
        let (w, h) = (self.width, self.height);
        let levels: Vec<u8> = source.pixels.iter().map(|&c| (c >> 8) as u8).collect();
        // SAFETY: the private vector has one level for every decoded pixel.
        let Some(grid) = (unsafe { Texels::from_raw(levels.as_ptr(), source.width, source.height) })
            .filter(|grid| grid.data.len() == levels.len())
        else {
            return;
        };
        let count = w as usize * h as usize;
        // SAFETY: calloc initializes the whole buffer. The image frees it.
        let Some(values) = std::ptr::NonNull::new(unsafe { calloc(count, 1) }.cast::<u8>()) else {
            return;
        };
        let out = unsafe { std::slice::from_raw_parts_mut(values.as_ptr(), count) };
        for (i, level) in out.iter_mut().enumerate() {
            let uv = v(
                (f64::from(i as i32 % w) + 0.5) / f64::from(w),
                (f64::from(i as i32 / w) + 0.5) / f64::from(h),
            );
            *level = (grid.height(uv) * 255. + 0.5) as u8;
        }
        self.relief = Some(values);
    }

    pub(crate) fn buffers(&mut self) -> (&mut [u32], Option<&mut [u8]>) {
        let n = self.width as usize * self.height as usize;
        // SAFETY: allocate initialized exactly n values per allocation.
        // The separate buffers cannot overlap and borrow this owner.
        unsafe {
            (
                std::slice::from_raw_parts_mut(self.colors.as_ptr(), n),
                self.relief
                    .map(|p| std::slice::from_raw_parts_mut(p.as_ptr(), n)),
            )
        }
    }

    pub(crate) fn install(self, map: &mut MaterialMap) -> bool {
        if !map.pixels.is_null() || !map.relief.is_null() {
            return false;
        }
        map.width = self.width;
        map.height = self.height;
        map.pixels = self.colors.as_ptr();
        map.relief = self.relief.map_or(null_mut(), std::ptr::NonNull::as_ptr);
        // The recipient frees this pair together in free_material_map.
        std::mem::forget(self);
        true
    }
}

impl Drop for TextureImage {
    fn drop(&mut self) {
        // SAFETY: only untransferred CRT allocations reach this destructor.
        unsafe {
            free(self.colors.as_ptr().cast());
            if let Some(p) = self.relief {
                free(p.as_ptr().cast());
            }
        }
    }
}

/// Prepare a map from borrowed, immutable inputs. The map's native
/// definition pointer is only an identity. Texture generation works on
/// an owned image and publishes it once both buffers are complete.
pub(crate) fn prepare_texture(
    map: &mut MaterialMap,
    library: PlanRef<'_>,
    definition: PlanRef<'_>,
    source: PlanRef<'_>,
    pixels: i32,
    linework: bool,
) -> bool {
    if map.prepared {
        return !map.pixels.is_null();
    }
    map.prepared = true;
    if definition.is_null()
        || !(1..=2048).contains(&pixels)
        || !map.pixels.is_null()
        || !map.relief.is_null()
    {
        return false;
    }
    if !linework {
        if definition.text(c"texture") == crate::material_generator::DRAFT_TEXTURE {
            return crate::material_generator::texture(definition, pixels, map.tint)
                .is_some_and(|image| image.install(map));
        }
        if let Some(id) = picture_id(definition) {
            let mut asset = source.field(c"textures").find_id(id);
            if asset.is_null() && source.is(c"id", id) && source.has(c"dataUrl") {
                asset = source;
            }
            map.width = 0;
            map.height = 0;
            let Some(decoded) = decode_asset(asset, pixels) else {
                // Generator settings can redraw a picture that was lost.
                return crate::material_generator::texture(definition, pixels, map.tint)
                    .is_some_and(|image| image.install(map));
            };
            let Some(mut image) = TextureImage::allocate(decoded.width, decoded.height, false)
            else {
                return false;
            };
            let (colors, _) = image.buffers();
            if decoded.pixels.len() != colors.len() {
                return false;
            }
            for (out, pixel) in colors.iter_mut().zip(decoded.pixels) {
                *out = (pixel & 0xff000000) | rgb_times(pixel, map.tint);
            }
            let relief = asset.text(c"reliefUrl").to_bytes();
            if !relief.is_empty() {
                if let Some(relief) = decode_url(relief, pixels.min(512)) {
                    image.add_relief(&relief);
                }
            }
            return image.install(map);
        }
        if let Some(tile) = generate_tile(library, definition, pixels, map.tint) {
            return tile.install(map);
        }
    }
    let pattern;
    let finish = if linework {
        pattern = finish_pattern(definition);
        let view = pattern.view();
        if view.is(c"type", c"none") {
            return false;
        }
        let pat = pattern_info(view);
        map.tile = pat.tile;
        map.angle = view.num(c"angle") * std::f64::consts::PI / 180.;
        map.offset = v(
            material_component(view, c"offset", 0, 0.),
            material_component(view, c"offset", 1, 0.),
        );
        Finish::Pattern(
            pat,
            view.number(c"lineWeight", 1.) * 0.075,
            parse_color(view.text(c"lineColor").to_bytes(), true).unwrap_or(0),
        )
    } else {
        let Some(g) = generator(definition) else {
            return false;
        };
        let tint = if definition.text(c"tint").is_empty() {
            g.base
        } else {
            map.tint
        };
        Finish::Generated(g, tint)
    };
    let Some(mut image) = TextureImage::allocate(pixels, pixels, false) else {
        return false;
    };
    paint_material(image.buffers().0, pixels as usize, map.color, finish);
    image.install(map)
}

/// # Safety
/// The caller exclusively owns the map and keeps its definition, source
/// images and scene library live throughout the synchronous decode.
#[no_mangle]
pub unsafe extern "C" fn material_pixels(
    map: *mut MaterialMap,
    p: *mut Json,
    pixels: i32,
    linework: bool,
) -> bool {
    let Some(map) = (unsafe { map.as_mut() }) else {
        return false;
    };
    if map.prepared {
        return !map.pixels.is_null();
    }
    let (library, definition, source) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(map.def),
            PlanRef::from_raw(p),
        )
    };
    prepare_texture(map, library, definition, source, pixels, linework)
}

#[test]
fn texture_publication_keeps_the_original_buffers_until_release() {
    assert!(TextureImage::tile(0).is_none());
    assert!(TextureImage::tile(2049).is_none());
    let mut map = MaterialMap::default();
    let mut image = TextureImage::tile(3).unwrap();
    let (colors, relief) = image.buffers();
    assert_eq!(colors, &[0; 9]);
    colors[8] = 123;
    relief.unwrap()[8] = 17;
    assert!(image.install(&mut map));
    let original = map.pixels;
    assert!(!TextureImage::tile(8).unwrap().install(&mut map));
    assert_eq!(map.pixels, original);
    // SAFETY: the map holds the two complete 3x3 allocations above.
    let view = unsafe { MaterialSample::borrow(&map) };
    assert_eq!(view.pixels.unwrap().data.last(), Some(&123));
    assert_eq!(view.relief.unwrap().data.last(), Some(&17));
    unsafe { free_material_map(&mut map) };
    assert!(map.pixels.is_null() && map.relief.is_null());
}

/// # Safety
/// Supply an exclusive scene book. The plan and all definitions used to
/// decode its maps must remain readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn prepare_map(
    book: *mut MaterialBook,
    index: i32,
    p: *mut Json,
    pixels: i32,
    linework: bool,
) -> bool {
    // SAFETY: the ABI caller owns the tables and pins the source data.
    let Some(mut_book) = (unsafe { SceneBook::borrow(book) }) else {
        return false;
    };
    unsafe { mut_book.prepare(index, p, pixels, linework) }
}

struct Studio<'a> {
    map: MaterialSample<'a>,
    right: V3,
    up: V3,
    eye: V3,
    w: i32,
    h: i32,
    center: V,
    scale: f64,
    sa: f64,
    ca: f64,
    contrast: f64,
    pixels: Vec<u32>,
    depth: Vec<f32>,
    vector: bool,
    mono: bool,
    background: u32,
}

#[derive(Copy, Clone, Default)]
struct SwatchVertex {
    pub point: V,
    pub uv: V,
    pub n: V3,
    pub depth: f64,
}
fn sample_uv(s: &Studio<'_>, mut pos: V) -> V {
    let m = &s.map;
    pos = sub(pos, m.offset);
    return v(
        (pos.x * s.ca + pos.y * s.sa) / m.tile.x,
        (pos.x * s.sa - pos.y * s.ca) / m.tile.y,
    );
}

fn luminance(c: u32) -> f64 {
    return (0.2126f64 * (((c >> 16) & 255u32) as f64)
        + 0.7152f64 * (((c >> 8) & 255u32) as f64)
        + 0.0722f64 * ((c & 255u32) as f64))
        / 255.0f64;
}

fn sample_light(s: &Studio<'_>, uv: V, mut n: V3, bg: u32, flat: bool) -> u32 {
    let m = &s.map;
    let tex: u32 = m.color(uv);
    let mut base: u32 = tex & 16777215u32;
    let mut alpha: f64 = if (flat as i32) != 0 || (s.vector as i32) != 0 {
        1.0f64
    } else {
        m.opacity
    };
    if !s.vector {
        alpha *= ((tex >> 24) as f64) / 255.0f64;
    }
    if !flat {
        if !s.vector && m.has_pixels() && m.bump > 0.0f64 {
            let h: f64 = m.height(uv);
            let dx: f64 = m.height(add(uv, v(1.0f64 / (m.width as f64), 0.0f64))) - h;
            let dy: f64 = m.height(add(uv, v(0.0f64, 1.0f64 / (m.height as f64)))) - h;
            n = normalized(plus(
                n,
                times(
                    V3 {
                        x: -dx,
                        y: dy,
                        z: 0.0f64,
                    },
                    m.bump * 2.0f64,
                ),
            ));
        }
        let d: f64 = fmax(
            0.0f64,
            dot3(
                n,
                V3 {
                    x: -0.4915f64,
                    y: 0.7372f64,
                    z: 0.4642f64,
                },
            ),
        );
        if s.vector {
            base = scale_color(base, 1.0f64 - 0.7f64 * s.contrast * (1.0f64 - d));
        } else {
            let lens: f64 = 1.0f64 - clamp(n.z, 0.0f64, 1.0f64);
            let f: f64 = pow(lens, 5.0f64);
            let gloss: f64 = 1.0f64 - m.rough;
            let highlight: f64 = pow(
                fmax(
                    0.0f64,
                    dot3(
                        n,
                        V3 {
                            x: -0.2872f64,
                            y: 0.4308f64,
                            z: 0.8553f64,
                        },
                    ),
                ),
                5.0f64 + 310.0f64 * gloss * gloss,
            );
            let light: f64 = (0.44f64 + 0.54f64 * d + 0.08f64 * n.y) * (1.0f64 - m.metal * 0.56f64);
            let r: V3 = plus(
                times(n, 2.0f64 * n.z),
                V3 {
                    x: 0.0f64,
                    y: 0.0f64,
                    z: -1i32 as f64,
                },
            );
            let window: f64 = clamp(
                1.0f64 - (fabs(r.x + 0.57f64) / 0.21f64 + fabs(r.y - 0.43f64) / 0.62f64),
                0.0f64,
                1.0f64,
            );
            let env: f64 = clamp(
                0.57f64
                    + 0.25f64 * r.y
                    + 0.18f64 * tanh(8.0f64 * (r.y + 0.18f64))
                    + window * 0.85f64,
                0.0f64,
                1.4f64,
            );
            let spec: f64 =
                (0.06f64 + 0.63f64 * gloss + 0.31f64 * m.metal) * highlight + 0.34f64 * f;
            let sheen: f64 = gloss * (0.05f64 + 0.32f64 * m.metal);
            base = scale_color(base, light + m.metal * env * 0.68f64);
            base = mix_rgba(base, scale_color(15200511u32, env), sheen);
            base = mix_rgba(base, 16777215u32, spec);
            if m.glow > 0.0f64 {
                base = mix_rgba(base, m.light, 1.0f64 - exp(-m.glow));
            }
            alpha *= 1.0f64 - clamp(m.transmission, 0.0f64, 1.0f64) * 0.64f64;
            alpha += f * (1.0f64 - alpha);
        }
    }
    if s.mono {
        base = scale_color(16777215u32, luminance(base));
    }
    return mix_rgba(bg, base, alpha) & 16777215u32;
}

fn studio_vertex(s: &Studio<'_>, pos: V3, normal: V3, uv: V) -> SwatchVertex {
    let xy0: V = v(dot3(pos, s.right), -dot3(pos, s.up));
    let sn: V3 = V3 {
        x: dot3(normal, s.right),
        y: dot3(normal, s.up),
        z: dot3(normal, s.eye),
    };
    return SwatchVertex {
        point: add(s.center, mul(xy0, s.scale)),
        uv: sample_uv(s, uv),
        n: sn,
        depth: dot3(pos, s.eye),
    };
}

fn studio_bg(s: &Studio<'_>, x: i32, y: i32) -> u32 {
    let bg = s.background;
    return scale_color(
        bg,
        (1.03f64 - (0.08f64 * (y as f64)) / (s.h as f64)) + (0.02f64 * (x as f64)) / (s.w as f64),
    );
}

fn swatch_triangle(s: &mut Studio<'_>, a: SwatchVertex, b: SwatchVertex, c: SwatchVertex) {
    let ab = sub(b.point, a.point);
    let ac = sub(c.point, a.point);
    let den = cross(ab, ac);
    if !den.is_finite() || den.abs() < 1e-10 {
        return;
    }
    let bounds = |a: f64, b: f64, c: f64, limit: i32| {
        let first = a.min(b.min(c)).floor().max(0.) as i32;
        let last = a.max(b.max(c)).ceil().min(f64::from(limit - 1)) as i32;
        first..=last
    };
    let columns = bounds(a.point.x, b.point.x, c.point.x, s.w);
    for j in bounds(a.point.y, b.point.y, c.point.y, s.h) {
        for i in columns.clone() {
            let q = sub(v(f64::from(i) + 0.5, f64::from(j) + 0.5), a.point);
            let t = cross(q, ac) / den;
            let u = cross(ab, q) / den;
            let w = 1. - t - u;
            if t < -1e-8 || u < -1e-8 || w < -1e-8 {
                continue;
            }
            let index = (j * s.w + i) as usize;
            let z = a.depth * w + b.depth * t + c.depth * u;
            if z <= f64::from(s.depth[index]) {
                continue;
            }
            s.depth[index] = z as f32;
            let uv = add(mul(a.uv, w), add(mul(b.uv, t), mul(c.uv, u)));
            let mut n = normalized(plus(times(a.n, w), plus(times(b.n, t), times(c.n, u))));
            if n.z < 0. {
                n = times(n, -1.);
            }
            s.pixels[index] = sample_light(s, uv, n, studio_bg(s, i, j), false);
        }
    }
}

fn sample_face(s: &mut Studio<'_>, normal: V3, length: f64, d: f64) {
    let center = times(normal, d);
    let u = if normal.y.abs() > 0.9 {
        V3 {
            x: 1.,
            y: 0.,
            z: 0.,
        }
    } else {
        V3 {
            x: normal.z,
            y: 0.,
            z: -normal.x,
        }
    };
    let up = normal3(normal, u);
    let verts: [SwatchVertex; 4] = std::array::from_fn(|i| {
        let x = if i & 1 != 0 { 0.5 } else { -0.5 } * length;
        let y = if i & 2 != 0 { 0.5 } else { -0.5 } * length;
        studio_vertex(
            s,
            plus(center, plus(times(u, x), times(up, y))),
            normal,
            v(x, y),
        )
    });
    swatch_triangle(s, verts[0], verts[1], verts[2]);
    swatch_triangle(s, verts[2], verts[1], verts[3]);
}

// Each profile has 80 sides and a shared seam. The pot, lid and sphere
// revolve around the vertical axis. The spout and handle follow a tube.
type ProfileRow = [SwatchVertex; 81];

fn studio_row(
    s: &mut Studio<'_>,
    prev: &mut ProfileRow,
    start: bool,
    center: V3,
    tangent: V,
    normal: V,
    radius: f64,
    length: f64,
    height: f64,
    tube: bool,
) {
    let axis = if tube {
        V3 {
            x: -tangent.y,
            y: tangent.x,
            z: 0.,
        }
    } else {
        V3 {
            x: 1.,
            y: 0.,
            z: 0.,
        }
    };
    let mut cur = [SwatchVertex::default(); 81];
    let sides = (cur.len() - 1) as f64;
    for (i, vertex) in cur.iter_mut().enumerate() {
        let u = i as f64 / sides - 0.5;
        let t = u * std::f64::consts::PI * 2.;
        let outward = plus(
            times(axis, sin(t)),
            V3 {
                x: 0.,
                y: 0.,
                z: cos(t),
            },
        );
        let n = if tube {
            outward
        } else {
            plus(
                times(outward, normal.x),
                V3 {
                    x: 0.,
                    y: normal.y,
                    z: 0.,
                },
            )
        };
        *vertex = studio_vertex(
            s,
            plus(center, times(outward, radius)),
            n,
            v(u * length, height),
        );
    }
    if !start {
        for (old, new) in prev.windows(2).zip(cur.windows(2)) {
            swatch_triangle(s, old[0], old[1], new[0]);
            swatch_triangle(s, new[0], old[1], new[1]);
        }
    }
    *prev = cur;
}

fn sample_sphere(s: &mut Studio<'_>) {
    let mut row = [SwatchVertex::default(); 81];
    for j in 0..=40 {
        let t = (f64::from(j) / 40. - 0.5) * std::f64::consts::PI;
        studio_row(
            s,
            &mut row,
            j == 0,
            V3 {
                x: 0.,
                y: 15. * sin(t),
                z: 0.,
            },
            v(0., 0.),
            v(cos(t), sin(t)),
            15. * cos(t),
            std::f64::consts::PI * 30.,
            15. * t,
            false,
        );
    }
}

fn profile_point(path: &[V3], u: f64) -> V3 {
    if path.len() < 2 {
        return path.first().copied().unwrap_or_default();
    }
    let i = (u.floor() as usize).min(path.len() - 2);
    let a = path[i.saturating_sub(1)];
    let b = path[i];
    let c = path[i + 1];
    let d = path[(i + 2).min(path.len() - 1)];
    let t: f64 = clamp(u - (i as f64), 0.0f64, 1.0f64);
    let q: f64 = t * t;
    let r: f64 = q * t;
    return plus(
        plus(
            times(a, 0.5f64 * (((-t) + 2.0f64 * q) - r)),
            times(b, (1.0f64 - 2.5f64 * q) + 1.5f64 * r),
        ),
        plus(
            times(c, 0.5f64 * ((t + 4.0f64 * q) - 3.0f64 * r)),
            times(d, 0.5f64 * (r - q)),
        ),
    );
}

fn sample_curve(s: &mut Studio<'_>, path: &[V3], tube: bool) {
    if path.len() < 2 {
        return;
    }
    let n = path.len();
    let mut row: [SwatchVertex; 81] = [SwatchVertex::default(); 81];
    let mut length0: f64 = 0.0f64;
    let mut prev: V = V::default();
    {
        for i in 0..=(n - 1).saturating_mul(5) {
            {
                let f: f64 = (i as f64) * 0.2f64;
                let a: V3 = profile_point(path, f - 0.01f64);
                let b: V3 = profile_point(path, f);
                let c: V3 = profile_point(path, f + 0.01f64);
                let dir: V = unit(v(c.x - a.x, c.y - a.y));
                let pos: V = v(b.x, b.y);
                if i != 0 {
                    length0 += dist(prev, pos);
                }
                prev = pos;
                studio_row(
                    s,
                    &mut row,
                    i == 0,
                    V3 {
                        x: if (tube as i32) != 0 { b.x } else { 0.0f64 },
                        y: b.y,
                        z: 0.0f64,
                    },
                    dir,
                    v(dir.y, -dir.x),
                    fmax(0.0f64, if (tube as i32) != 0 { b.z } else { b.x }),
                    (if (tube as i32) != 0 { 9 } else { 48 }) as f64,
                    if (tube as i32) != 0 { length0 } else { b.y },
                    tube,
                );
            }
        }
    }
}

fn sample_teapot(s: &mut Studio<'_>) {
    const body: &[V3; 13] = &[
        V3 {
            x: 0.0f64,
            y: -7i32 as f64,
            z: 0.0,
        },
        V3 {
            x: 6.4f64,
            y: -7i32 as f64,
            z: 0.0,
        },
        V3 {
            x: 7.2f64,
            y: -6.7f64,
            z: 0.0,
        },
        V3 {
            x: 7.15f64,
            y: -6.3f64,
            z: 0.0,
        },
        V3 {
            x: 8.6f64,
            y: -5.3f64,
            z: 0.0,
        },
        V3 {
            x: 9.8f64,
            y: -3.8f64,
            z: 0.0,
        },
        V3 {
            x: 10.0f64,
            y: -1.5f64,
            z: 0.0,
        },
        V3 {
            x: 9.1f64,
            y: 1.9f64,
            z: 0.0,
        },
        V3 {
            x: 7.9f64,
            y: 4.6f64,
            z: 0.0,
        },
        V3 {
            x: 7.9f64,
            y: 5.35f64,
            z: 0.0,
        },
        V3 {
            x: 7.3f64,
            y: 5.55f64,
            z: 0.0,
        },
        V3 {
            x: 7.0f64,
            y: 5.4f64,
            z: 0.0,
        },
        V3 {
            x: 6.95f64,
            y: 5.05f64,
            z: 0.0,
        },
    ];
    const top: &[V3; 10] = &[
        V3 {
            x: 0.0f64,
            y: 5.0f64,
            z: 0.0,
        },
        V3 {
            x: 6.85f64,
            y: 5.2f64,
            z: 0.0,
        },
        V3 {
            x: 6.9f64,
            y: 5.58f64,
            z: 0.0,
        },
        V3 {
            x: 6.6f64,
            y: 5.82f64,
            z: 0.0,
        },
        V3 {
            x: 3.3f64,
            y: 6.7f64,
            z: 0.0,
        },
        V3 {
            x: 1.0f64,
            y: 7.3f64,
            z: 0.0,
        },
        V3 {
            x: 1.5f64,
            y: 8.3f64,
            z: 0.0,
        },
        V3 {
            x: 1.75f64,
            y: 8.9f64,
            z: 0.0,
        },
        V3 {
            x: 1.29f64,
            y: 9.5f64,
            z: 0.0,
        },
        V3 {
            x: 0.0f64,
            y: 9.8f64,
            z: 0.0,
        },
    ];
    const grip: &[V3; 7] = &[
        V3 {
            x: -7.5f64,
            y: 3.2f64,
            z: 0.92f64,
        },
        V3 {
            x: -10.9f64,
            y: 4.1f64,
            z: 1.12f64,
        },
        V3 {
            x: -14.4f64,
            y: 3.6f64,
            z: 0.95f64,
        },
        V3 {
            x: -15.5f64,
            y: 1.7f64,
            z: 0.92f64,
        },
        V3 {
            x: -14.2f64,
            y: -1.5f64,
            z: 0.9f64,
        },
        V3 {
            x: -11.5f64,
            y: -3.8f64,
            z: 1.08f64,
        },
        V3 {
            x: -8.55f64,
            y: -4.8f64,
            z: 1.27f64,
        },
    ];
    const spout: &[V3; 9] = &[
        V3 {
            x: 7.4f64,
            y: -2i32 as f64,
            z: 3.05f64,
        },
        V3 {
            x: 10.8f64,
            y: -1.22f64,
            z: 2.55f64,
        },
        V3 {
            x: 12.5f64,
            y: 1.1f64,
            z: 1.77f64,
        },
        V3 {
            x: 13.65f64,
            y: 4.0f64,
            z: 1.15f64,
        },
        V3 {
            x: 15.55f64,
            y: 5.48f64,
            z: 1.2f64,
        },
        V3 {
            x: 16.35f64,
            y: 5.95f64,
            z: 1.68f64,
        },
        V3 {
            x: 16.32f64,
            y: 6.1f64,
            z: 1.46f64,
        },
        V3 {
            x: 15.48f64,
            y: 5.6f64,
            z: 0.94f64,
        },
        V3 {
            x: 14.1f64,
            y: 4.6f64,
            z: 0.85f64,
        },
    ];
    sample_curve(s, body, false);
    sample_curve(s, top, false);
    sample_curve(s, grip, true);
    sample_curve(s, spout, true);
}

/// Rendering needs only the view settings, never the preview's model or
/// host pointers. These fields can outlive a synchronous inspector update.
#[derive(Clone, Copy)]
struct SampleView {
    yaw: f64,
    pitch: f64,
    pan: V,
    scale: f64,
    shape: usize,
    flat: bool,
    vector: bool,
    mono: bool,
}

impl From<&SpecPreview> for SampleView {
    fn from(p: &SpecPreview) -> Self {
        let flat = p.technique >= 4;
        Self {
            yaw: p.yaw,
            pitch: p.pitch,
            pan: p.pan,
            scale: p.scale,
            shape: p.technique.clamp(0, 5) as usize,
            flat,
            vector: p.technique == 5 || (!flat && p.weights),
            mono: p.monochrome,
        }
    }
}

#[derive(Clone, Copy)]
struct SampleSize {
    width: i32,
    height: i32,
    count: usize,
}

impl SampleSize {
    fn new(r: tagRECT) -> Option<Self> {
        let width = r.right.checked_sub(r.left)?;
        let height = r.bottom.checked_sub(r.top)?;
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return None;
        }
        let count = (width as usize).checked_mul(height as usize)?;
        (count <= 4_194_304).then_some(Self {
            width,
            height,
            count,
        })
    }
}

fn render_sample(
    map: MaterialSample<'_>,
    view: SampleView,
    size: SampleSize,
    contrast: f64,
    dark: bool,
) -> Vec<u32> {
    let (w, h) = (size.width, size.height);
    let cy = cos(view.yaw);
    let sy = sin(view.yaw);
    let ct = cos(view.pitch);
    let st = sin(view.pitch);
    let span = [36., 35., 45., 62., 48., 48.][view.shape];
    let right = V3 {
        x: cy,
        y: 0.,
        z: -sy,
    };
    let eye = V3 {
        x: sy * ct,
        y: st,
        z: cy * ct,
    };
    let mut s = Studio {
        right,
        eye,
        up: normal3(eye, right),
        w,
        h,
        center: add(v(f64::from(w) * 0.5, f64::from(h) * 0.5), view.pan),
        scale: f64::from(w.min(h)) / span * clamp(view.scale, 0.1, 30.),
        sa: sin(map.angle),
        ca: cos(map.angle),
        vector: view.vector,
        mono: view.mono,
        background: match (dark, view.vector) {
            (true, true) => 4868684,
            (true, false) => 3552825,
            (false, true) => 16777215,
            (false, false) => 15395045,
        },
        contrast,
        map,
        pixels: vec![0; size.count],
        depth: if view.flat {
            Vec::new()
        } else {
            vec![f32::NEG_INFINITY; size.count]
        },
    };
    if view.flat {
        let normal = V3 {
            x: 0.,
            y: 0.,
            z: 1.,
        };
        for j in 0..h {
            for i in 0..w {
                let uv = sample_uv(
                    &s,
                    v(
                        (f64::from(i) + 0.5 - s.center.x) / s.scale,
                        (s.center.y - f64::from(j) - 0.5) / s.scale,
                    ),
                );
                let bg = if (i / 10 + j / 10) & 1 != 0 {
                    15658734
                } else {
                    13421772
                };
                s.pixels[(j * w + i) as usize] = sample_light(&s, uv, normal, bg, true);
            }
        }
        return s.pixels;
    }

    let base = [7., 15., 12., 0.][view.shape];
    for j in 0..h {
        for i in 0..w {
            let x = (f64::from(i) - s.center.x) / s.scale;
            let y = (f64::from(j) - s.center.y) / s.scale - base * ct;
            let d = (x - 1.5) * (x - 1.5) / 120. + y * y / (4. + 48. * st * st);
            let shade = if view.vector || base == 0. {
                1.
            } else {
                1. - 0.33 * exp(-d)
            };
            s.pixels[(j * w + i) as usize] = scale_color(studio_bg(&s, i, j), shade);
        }
    }
    match view.shape {
        0 => sample_teapot(&mut s),
        1 => sample_sphere(&mut s),
        2 => {
            for normal in [
                V3 {
                    x: 1.,
                    y: 0.,
                    z: 0.,
                },
                V3 {
                    x: -1.,
                    y: 0.,
                    z: 0.,
                },
                V3 {
                    x: 0.,
                    y: 1.,
                    z: 0.,
                },
                V3 {
                    x: 0.,
                    y: -1.,
                    z: 0.,
                },
                V3 {
                    x: 0.,
                    y: 0.,
                    z: 1.,
                },
                V3 {
                    x: 0.,
                    y: 0.,
                    z: -1.,
                },
            ] {
                if dot3(s.eye, normal) > 0. {
                    sample_face(&mut s, normal, 24., 12.);
                }
            }
        }
        _ => sample_face(
            &mut s,
            V3 {
                x: 0.,
                y: 1.,
                z: 0.,
            },
            42.,
            0.,
        ),
    }
    if view.vector {
        let stride = w as usize;
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let t = (j * w + i) as usize;
                if s.depth[t].is_finite()
                    && [t + 1, t - 1, t - stride, t + stride]
                        .iter()
                        .any(|&k| !s.depth[k].is_finite())
                {
                    s.pixels[t] = 0x222222;
                }
            }
        }
    }
    s.pixels
}

/// # Safety
/// The caller is on the editor thread with a valid output DC. The map
/// owns its buffers, its definition and the optional image stay readable,
/// and the map must not be replaced or accessed again while being prepared.
pub(crate) unsafe fn paint_material_sample(
    preview: &SpecPreview,
    dc: *mut c_void,
    r: tagRECT,
    map: &mut MaterialMap,
    image: PlanRef<'_>,
) -> bool {
    if dc.is_null() || map.def.is_null() {
        return false;
    }
    let Some(size) = SampleSize::new(r) else {
        return false;
    };
    let view = SampleView::from(preview);
    // SAFETY: the pinned definition and source are read only to prepare
    // the map. No editor pointers are passed to the pixel renderer.
    let (drawing, definition, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(map.def),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let source = match picture_id(definition) {
        Some(id) if !image.is_null() && image.id() == id => image,
        Some(id)
            if !drawing
                .field(c"textures")
                .children()
                .any(|item| item.id() == id) =>
        unsafe { PlanRef::from_raw(app().catalog.get()) },
        _ => drawing,
    };
    prepare_texture(map, library, definition, source, 256, view.vector);
    let contrast = if view.vector {
        let shading = finish_pattern(definition).view().number(c"shading", 50.);
        clamp(shading / 100., 0., 1.)
    } else {
        0.
    };
    // SAFETY: material_pixels prepared both grids or selected the solid
    // fallback. Only immutable reads occur until render_sample returns.
    let sample = unsafe { MaterialSample::borrow(map) };
    let pixels = render_sample(sample, view, size, contrast, ui_colors().dark);
    let Some(image) = Dib32::top_down(size.width, size.height, &pixels) else {
        return false;
    };
    // SAFETY: the caller owns the paint DC and the private grid stays
    // live through the synchronous unscaled copy.
    unsafe {
        image.copy_to(
            dc,
            tagPOINT {
                x: r.left,
                y: r.top,
            },
        )
    }
}

/// # Safety
/// Supply a readable preview, an exclusive material map, a valid editor
/// DC and an optional live image as required by paint_material_sample.
#[no_mangle]
pub unsafe extern "C" fn sample_preview(
    p: *mut SpecPreview,
    dc: *mut c_void,
    r: tagRECT,
    map: *mut MaterialMap,
    image: *mut Json,
) -> bool {
    if p.is_null() || map.is_null() {
        return false;
    }
    unsafe { paint_material_sample(&*p, dc, r, &mut *map, PlanRef::from_raw(image)) }
}

/// # Safety
/// The output must be a writable CRT stream for the whole synchronous
/// call. Do not close it until the encoder returns.
unsafe fn encode_file(file: *mut c_void, spec: ImageSpec, rows: &mut MemoryRows<'_>) -> bool {
    if file.is_null() || spec.pixels() > 64_000_000 {
        return false;
    }
    if spec.format == Format::Webp {
        return crate::webp::encode_native(
            file,
            rows,
            spec.width,
            spec.height,
            spec.quality as i32,
        );
    }
    with_wic_bytes(spec, rows, |bytes| {
        // SAFETY: the writer owns the open file and borrows the encoded
        // bytes only while the underlying WIC stream is locked.
        (unsafe { fwrite(bytes.as_ptr().cast_mut().cast(), 1, bytes.len(), file) }) == bytes.len()
    })
}

/// Lend each encoded image without an extra copy or an untracked pointer.
pub(crate) fn with_encoded_pixels(
    spec: ImageSpec,
    pixels: &[u32],
    write: impl FnOnce(&[u8]) -> bool,
) -> bool {
    if pixels.len() != spec.pixels() || spec.pixels() > 64_000_000 || spec.format == Format::Webp {
        return false;
    }
    let Some(mut rows) = MemoryRows::new(bgra_bytes(pixels), spec.width, spec.height) else {
        return false;
    };
    with_wic_bytes(spec, &mut rows, write)
}

fn with_wic_bytes(
    spec: ImageSpec,
    rows: &mut MemoryRows<'_>,
    write: impl FnOnce(&[u8]) -> bool,
) -> bool {
    let Some(_apartment) = ComApartment::try_single_threaded() else {
        return false;
    };
    // SAFETY: the apartment guard outlives the factory, stream and data.
    let Some(factory) = (unsafe { imaging_factory() }) else {
        return false;
    };
    let Some(mut stream) = EncodedStream::create(factory.lend(), spec, rows) else {
        return false;
    };
    let Some(data) = stream.lock() else {
        return false;
    };
    write(data.bytes())
}

/// # Safety
/// The caller owns a writable CRT stream until this call completes.
pub(crate) unsafe fn write_image(file: *mut c_void, spec: ImageSpec, pixels: &[u32]) -> bool {
    let Some(mut rows) = MemoryRows::new(bgra_bytes(pixels), spec.width, spec.height) else {
        return false;
    };
    encode_file(file, spec, &mut rows)
}

pub(crate) fn save_pixels(
    path: &DrawingPath,
    spec: ImageSpec,
    pixels: &[u32],
    canceled: impl Fn() -> bool,
) -> bool {
    if spec.pixels() != pixels.len() || spec.pixels() > 64_000_000 || canceled() {
        return false;
    }
    let Some(file) = StagedFile::create(path) else {
        return false;
    };
    // SAFETY: the stream is open and exclusively owned by this guard.
    let ok = unsafe { write_image(file.stream(), spec, pixels) };
    file.finish(ok && !canceled())
}

#[no_mangle]
pub unsafe extern "C" fn encode_pixels(
    file: *mut c_void,
    pixels: *mut u8,
    width: i32,
    height: i32,
    options: *mut Json,
) -> bool {
    if file.is_null() || pixels.is_null() {
        return false;
    }
    let Some(spec) = ImageSpec::new(width, height, PlanRef::from_raw(options)) else {
        return false;
    };
    if spec.pixels() > 64_000_000 {
        return false;
    }
    let Some(mut rows) = spec.native(pixels) else {
        return false;
    };
    encode_file(file, spec, &mut rows)
}

#[no_mangle]
pub unsafe extern "C" fn write_pixels(
    f: *mut c_void,
    pixels: *mut u8,
    width: i32,
    height: i32,
) -> bool {
    return encode_pixels(f, pixels, width, height, null_mut::<Json>());
}

#[forbid(unsafe_code)]
mod radiance {
    pub(super) const MAX_BYTES: usize = 12 * 1024 * 1024;
    type Pixel = [u8; 4];

    fn line<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
        let n = data.iter().take(1024).position(|&b| b == b'\n')?;
        let (line, rest) = data.split_at(n);
        *data = &rest[1..];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        (!line.contains(&0)).then_some(line)
    }

    fn spaces(input: &mut &[u8]) {
        while input.first().is_some_and(|b| matches!(b, b' ' | 9..=13)) {
            *input = &input[1..];
        }
    }

    fn axis(input: &mut &[u8]) -> Option<(u8, bool, usize)> {
        spaces(input);
        let [sign @ (b'+' | b'-'), axis @ (b'X' | b'Y'), rest @ ..] = *input else {
            return None;
        };
        *input = rest;
        spaces(input);
        let digits = input.strip_prefix(b"+").unwrap_or(input);
        let mut n = 0;
        let mut used = usize::from(digits.len() != input.len());
        for &digit in digits
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .take(6 - used)
        {
            n = n * 10 + usize::from(digit - b'0');
            used += 1;
        }
        *input = &input[used..];
        (1..=16384)
            .contains(&n)
            .then_some((*axis, *sign == b'+', n))
    }

    /// Old RGBE run lengths continue in successively higher bytes.
    fn interleaved(data: &mut &[u8], row: &mut [Pixel]) -> Option<()> {
        let mut shift = 0;
        let mut i = 0;
        while i < row.len() {
            let (pixel, rest) = data.split_first_chunk::<4>()?;
            *data = rest;
            if pixel[..3] == [1, 1, 1] {
                if i == 0 || shift > 16 {
                    return None;
                }
                let end = i + (usize::from(pixel[3]) << shift);
                let prev = row[i - 1];
                row.get_mut(i..end)?.fill(prev);
                i = end;
                shift += 8;
            } else {
                row[i] = *pixel;
                i += 1;
                shift = 0;
            }
        }
        Some(())
    }

    fn scanline(data: &mut &[u8], row: &mut [Pixel]) -> Option<()> {
        let ([r, g, hi, lo], rest) = data.split_first_chunk::<4>()?;
        if row.len() < 8 || (*r, *g) != (2, 2) || *hi >= 128 {
            return interleaved(data, row);
        }
        if usize::from(u16::from_be_bytes([*hi, *lo])) != row.len() {
            return None;
        }
        *data = rest;
        for channel in 0..4 {
            let mut tail = &mut row[..];
            while !tail.is_empty() {
                let (&code, rest) = data.split_first()?;
                let run = usize::from(if code > 128 { code - 128 } else { code });
                if run == 0 || run > tail.len() {
                    return None;
                }
                let (dest, next) = tail.split_at_mut(run);
                if code > 128 {
                    let (&value, bytes) = rest.split_first()?;
                    for pixel in dest {
                        pixel[channel] = value;
                    }
                    *data = bytes;
                } else {
                    let (values, bytes) = rest.split_at_checked(run)?;
                    for (pixel, &value) in dest.iter_mut().zip(values) {
                        pixel[channel] = value;
                    }
                    *data = bytes;
                }
                tail = next;
            }
        }
        Some(())
    }

    pub(super) struct Image<'a> {
        data: &'a [u8],
        first_x: bool,
        forward: [bool; 2],
        pub width: usize,
        pub height: usize,
    }

    impl<'a> Image<'a> {
        pub fn parse(mut data: &'a [u8]) -> Option<Self> {
            let len = data.len();
            if !(16..=MAX_BYTES).contains(&len)
                || !matches!(line(&mut data)?, b"#?RADIANCE" | b"#?RGBE")
            {
                return None;
            }
            let mut format = false;
            loop {
                if len - data.len() > 65536 {
                    return None;
                }
                match line(&mut data)? {
                    b"" => break,
                    b"FORMAT=32-bit_rle_rgbe" => format = true,
                    _ => (),
                }
            }
            let mut size = line(&mut data)?;
            let (a, first, n) = axis(&mut size)?;
            let (b, second, m) = axis(&mut size)?;
            spaces(&mut size);
            if !format || a == b || !size.is_empty() || n * m > 16777216 {
                return None;
            }
            let first_x = a == b'X';
            let (width, height) = if first_x { (n, m) } else { (m, n) };
            Some(Self {
                data,
                first_x,
                forward: [first, second],
                width,
                height,
            })
        }

        /// The file can run along either axis in either direction.
        /// Decode one row at a time, including when only validating an import.
        pub fn decode(&self, mut put: impl FnMut(usize, u32)) -> Option<()> {
            let mut data = self.data;
            let (n, m) = if self.first_x {
                (self.width, self.height)
            } else {
                (self.height, self.width)
            };
            let mut row = Vec::new();
            row.try_reserve_exact(m).ok()?;
            row.resize(m, [0; 4]);
            for i in 0..n {
                scanline(&mut data, &mut row)?;
                let major = if self.forward[0] { i } else { n - 1 - i };
                for (j, &[r, g, b, e]) in row.iter().enumerate() {
                    let minor = if self.forward[1] { j } else { m - 1 - j };
                    let (x, y) = if self.first_x {
                        (major, minor)
                    } else {
                        (minor, major)
                    };
                    let slot = (self.height - 1 - y) * self.width + x;
                    put(slot, u32::from_be_bytes([e, r, g, b]));
                }
            }
            Some(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn read(size: &str, body: &[u8]) -> Option<Vec<u32>> {
            let mut source =
                format!("#?RGBE\r\nFORMAT=32-bit_rle_rgbe\r\n\r\n{size}\n").into_bytes();
            source.extend(body);
            let image = Image::parse(&source)?;
            let mut out = vec![0; image.width * image.height];
            image.decode(|i, p| out[i] = p)?;
            Some(out)
        }

        #[test]
        fn orientation_and_channel_order() {
            let p = [2, 3, 4, 128, 5, 6, 7, 129, 8, 9, 10, 130, 11, 12, 13, 131];
            let [a, b, c, d] = [0x80020304, 0x81050607, 0x8208090a, 0x830b0c0d];
            for (size, expected) in [
                ("-Y 2 +X 2", [a, b, c, d]),
                ("+Y 2 -X 2", [d, c, b, a]),
                ("+X 2 +Y 2", [b, d, a, c]),
                ("-X 2 -Y 2", [c, a, d, b]),
                ("+Y 2 +X 2", [c, d, a, b]),
                ("-Y 2 -X 2", [b, a, d, c]),
                ("+X 2 -Y 2", [a, c, b, d]),
                ("-X 2 +Y 2", [d, b, c, a]),
            ] {
                assert_eq!(read(size, &p).unwrap(), expected);
            }
        }
        #[test]
        fn plane_runs_and_truncation() {
            let row = [
                2, 2, 0, 8, 136, 100, 8, 1, 2, 3, 4, 5, 6, 7, 8, 136, 12, 136, 128,
            ];
            for i in 0..row.len() {
                assert!(read("-Y 1 +X 8", &row[..i]).is_none());
            }
            let pixels = read("-Y 1 +X 8", &row).unwrap();
            assert_eq!(pixels[7], 0x8064080c);
            for bad in [0, 9, 137] {
                let mut malformed = row;
                malformed[4] = bad;
                assert!(read("-Y 1 +X 8", &malformed).is_none());
            }
        }
        #[test]
        fn multi_byte_repeats_are_bounded() {
            let row = [8, 7, 6, 5, 1, 1, 1, 0, 1, 1, 1, 1];
            assert_eq!(read("-Y 1 +X 257", &row).unwrap(), vec![0x05080706; 257]);
            assert!(read("-Y 1 +X 256", &row).is_none());
            assert!(read("-Y 1 +X 1", &row[4..]).is_none());
        }
        #[test]
        fn invalid_headers_are_rejected() {
            for size in [
                "-X 2 +X 2",
                "+Y 1 +X 1 extra",
                "-Y 1 +X 0",
                "-Y 1 +X 16385",
                "+X 1 -Y 1\0",
                "-Y 5000 +X 5000",
            ] {
                let src = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n{size}\n");
                assert!(Image::parse(src.as_bytes()).is_none());
            }
        }
    }
}

/// # Safety
/// The input must span length0 bytes. Outputs must be writable and independent.
/// Successful callers release the pixel array with the C runtime.
#[no_mangle]
pub unsafe extern "C" fn read_hdr(
    data: *mut u8,
    length0: usize,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    pixels.write(null_mut());
    width.write(0);
    height.write(0);
    if data.is_null() || length0 > radiance::MAX_BYTES {
        return false;
    }
    let Some(image) = radiance::Image::parse(std::slice::from_raw_parts(data, length0)) else {
        return false;
    };
    let len = image.width * image.height;
    let buffer = malloc(len * size_of::<u32>()).cast::<std::mem::MaybeUninit<u32>>();
    if buffer.is_null() {
        return false;
    }
    // SAFETY: the dimensions are bounded and malloc provided len uninitialized slots.
    let out = std::slice::from_raw_parts_mut(buffer, len);
    if image
        .decode(|i, p| {
            out[i].write(p);
        })
        .is_none()
    {
        free(buffer.cast());
        return false;
    }
    // Each axis visits every coordinate once, so all pixels are initialized.
    pixels.write(buffer.cast());
    width.write(image.width as i32);
    height.write(image.height as i32);
    true
}

pub(crate) fn panorama_from_file(path: &DrawingPath) -> Option<json::Owned> {
    use std::io::Read;
    use std::os::windows::ffi::OsStringExt;
    let file = std::fs::File::open(std::ffi::OsString::from_wide(path.units())).ok()?;
    let len = file.metadata().ok()?.len();
    if !(16..=radiance::MAX_BYTES as u64).contains(&len) {
        return None;
    }
    let mut data = Vec::new();
    data.try_reserve_exact(len as usize + 1).ok()?;
    if file.take(len + 1).read_to_end(&mut data).ok()? != len as usize {
        return None;
    }
    let image = radiance::Image::parse(&data)?;
    image.decode(|_, _| {})?;
    let mut img = json::Owned::empty_object();
    if !embed_bytes(img.edit(), &data, b"data:application/octet-stream;base64,") {
        return None;
    }
    let name = path.units().rsplit(|&c| c == 92).next().unwrap_or_default();
    let mut target = img.edit();
    target.set_text(c"name", &picture_name_from_file(name, c"Panorama"));
    target.set_number(c"width", image.width as f64);
    target.set_number(c"height", image.height as f64);
    target.set_flag(c"hdr", true);
    Some(img)
}

/// # Safety
/// The input is terminated. The caller lends a live object for the
/// completed panorama, with no other outstanding borrows.
#[no_mangle]
pub unsafe extern "C" fn import_hdr(path: *mut u16, img: *mut Json) -> bool {
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let Some(image) = panorama_from_file(&path) else {
        return false;
    };
    let mut target = unsafe { PlanEdit::from_raw(img) };
    if target.view().kind() != OBJECT {
        return false;
    }
    target.merge(image);
    true
}

fn decode_hdr(url: &[u8]) -> Option<DecodedPicture> {
    let data = image_bytes(url, true)?;
    let image = radiance::Image::parse(&data)?;
    let len = image.width.checked_mul(image.height)?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(len).ok()?;
    pixels.resize(len, 0);
    image.decode(|i, p| pixels[i] = p)?;
    Some(DecodedPicture {
        pixels,
        width: image.width as i32,
        height: image.height as i32,
    })
}

use std::sync::Arc;
pub(crate) struct Backdrop {
    source: Box<[u8]>,
    hdr: bool,
    picture: Option<DecodedPicture>,
}

impl Backdrop {
    pub(crate) fn image(&self) -> Option<(&[u32], i32, i32, bool)> {
        let picture = self.picture.as_ref()?;
        Some((&picture.pixels, picture.width, picture.height, self.hdr))
    }

    /// Transfer one reference to the C caller. Only sky_free takes it back.
    pub(crate) fn native(self: Arc<Self>, mut sky: Sky) -> Sky {
        sky.hdr = self.hdr;
        (sky.pixels, sky.w, sky.h) = self
            .image()
            .map_or((null_mut(), 0, 0), |(pixels, w, h, _)| {
                (pixels.as_ptr().cast_mut(), w, h)
            });
        sky.image = Arc::into_raw(self).cast_mut().cast();
        sky
    }
}

thread_local! {
    static BACKDROP: std::cell::RefCell<Option<Arc<Backdrop>>> = const {std::cell::RefCell::new(None)};
    static BACKDROP_REVISION:std::cell::Cell<u64>=const{std::cell::Cell::new(0)};
}

/// Finish reading the drawing before entering a decoder that can dispatch
/// Windows messages. A cache hit just acquires another immutable reference.
pub(crate) struct BackdropRequest(BackdropSource);
enum BackdropSource {
    Cached(Arc<Backdrop>),
    Bytes { source: Box<[u8]>, hdr: bool },
}

impl BackdropRequest {
    pub(crate) fn capture(asset: PlanRef<'_>) -> Option<Self> {
        Self::read(asset.text(c"src").to_bytes(), asset.flag(c"hdr"))
    }

    fn read(source: &[u8], hdr: bool) -> Option<Self> {
        if source.is_empty() || source.len() > 16 * 1024 * 1024 {
            return None;
        }
        let active = BACKDROP.with_borrow(|slot| {
            slot.as_ref()
                .filter(|v| v.hdr == hdr && v.source.as_ref() == source)
                .cloned()
        });
        Some(Self(match active {
            Some(data) => BackdropSource::Cached(data),
            None => BackdropSource::Bytes {
                source: source.into(),
                hdr,
            },
        }))
    }

    pub(crate) fn load(self) -> Arc<Backdrop> {
        self.decode_with(|source, hdr| {
            if hdr {
                decode_hdr(source)
            } else {
                decode_url(source, 4096)
            }
        })
    }

    fn decode_with(
        self,
        decode: impl FnOnce(&[u8], bool) -> Option<DecodedPicture>,
    ) -> Arc<Backdrop> {
        let (source, hdr) = match self.0 {
            BackdropSource::Cached(data) => return data,
            BackdropSource::Bytes { source, hdr } => (source, hdr),
        };
        clear_backdrop();
        let revision = BACKDROP_REVISION.get();
        let picture = decode(&source, hdr);
        let loaded = Arc::new(Backdrop {
            source,
            hdr,
            picture,
        });
        // A nested request or invalidation takes precedence. The outer
        // frame still owns its result, without evicting the newer image.
        if BACKDROP_REVISION.get() == revision {
            BACKDROP.set(Some(Arc::clone(&loaded)));
        }
        loaded
    }
}

#[no_mangle]
pub extern "C" fn clear_backdrop() {
    BACKDROP_REVISION.set(BACKDROP_REVISION.get().wrapping_add(1));
    BACKDROP.take();
}

/// # Safety
/// A non-null sky must be exclusively owned and initialized. Free each
/// successful sky once. A shallow C copy does not acquire a reference.
#[no_mangle]
pub unsafe extern "C" fn sky_free(s: *mut Sky) {
    let Some(sky) = (unsafe { s.as_mut() }) else {
        return;
    };
    let old = std::mem::take(sky);
    if !old.image.is_null() {
        // SAFETY: backdrop_image put exactly one Arc in this opaque field.
        // Clear the field first, so a repeated cleanup cannot release it twice.
        std::mem::drop(unsafe { Arc::from_raw(old.image.cast::<Backdrop>()) });
    }
}

/// # Safety
/// Supply a fresh sky and a readable asset. The exported pixels are read-only
/// and valid until sky_free. The image field holds the sky's own reference,
/// so cache replacement cannot invalidate a worker's view of the image.
#[no_mangle]
pub unsafe extern "C" fn backdrop_image(s: *mut Sky, asset: *mut Json) {
    if s.is_null() {
        return;
    }
    // SAFETY: the source is read only while copying the request.
    let Some(request) = BackdropRequest::capture(unsafe { PlanRef::from_raw(asset) }) else {
        return;
    };
    let loaded = request.load().native(Sky::default());
    // SAFETY: only these fields are initialized by the native image API.
    // Transfer the one strong reference even when the decode failed.
    unsafe {
        (*s).image = loaded.image;
        (*s).pixels = loaded.pixels;
        (*s).w = loaded.w;
        (*s).h = loaded.h;
        (*s).hdr = loaded.hdr;
    }
}

#[test]
fn backdrop_replacement_does_not_release_a_worker_reference() {
    let first = BackdropRequest::read(b"invalid", true).unwrap().load();
    assert!(first.picture.is_none());
    assert!(Arc::ptr_eq(
        &first,
        &BackdropRequest::read(b"invalid", true).unwrap().load()
    ));
    let weak = Arc::downgrade(&first);
    let next = BackdropRequest::read(b"second", true).unwrap().load();
    assert!(!Arc::ptr_eq(&first, &next));
    clear_backdrop();
    assert_eq!(weak.strong_count(), 1);
    std::thread::spawn(move || assert_eq!(&*first.source, b"invalid"))
        .join()
        .unwrap();
    assert!(weak.upgrade().is_none());
}

#[test]
fn image_decoding_checks_dimensions_color_and_payloads() {
    assert!(DecodedPicture::blank(0, 4).is_none());
    assert!(DecodedPicture::blank(4097, 1).is_none());
    let mut image = DecodedPicture::blank(2, 1).unwrap();
    assert_eq!(image.average(), 0xffffff);
    image
        .pixels
        .copy_from_slice(&[0x80_80_40_20, 0x00_ff_ff_ff]);
    assert_eq!(image.average(), 0x804020);
    assert_eq!(image.colors()[0], [32, 64, 128, 128]);
    assert!(image_bytes(b"data:image/png;base64,", false).is_none());
    assert!(image_bytes(b"data:text/plain;base64,QUJD", false).is_none());
    assert_eq!(
        image_bytes(b"data:image/png;base64,QUJD", false).unwrap(),
        b"ABC"
    );
}

#[cfg(test)]
mod sampling_tests {
    use super::*;

    #[test]
    fn sample_size_bounds_area_and_coordinate_differences() {
        let mut rect = tagRECT {
            left: 0,
            top: 0,
            right: 4096,
            bottom: 1024,
        };
        assert_eq!(SampleSize::new(rect).unwrap().count, 4_194_304);
        rect.bottom += 1;
        assert!(SampleSize::new(rect).is_none());
        rect.bottom = 1;
        rect.right = 4097;
        assert!(SampleSize::new(rect).is_none());
        rect.left = i32::MIN;
        assert!(SampleSize::new(rect).is_none());
        rect.left = 4097;
        assert!(SampleSize::new(rect).is_none());
        rect.left = 4096;
        rect.top = i32::MIN;
        assert!(SampleSize::new(rect).is_none());
    }

    #[test]
    fn every_shape_handles_a_one_pixel_edge_and_translated_views() {
        let map = MaterialMap {
            color: 0x204060,
            tile: v(12., 12.),
            opacity: 1.,
            ..Default::default()
        };
        for technique in [i32::MIN, 0, 1, 2, 3, 4, 5, i32::MAX] {
            for (width, height) in [(1, 1), (2, 7), (7, 1), (16, 17)] {
                let preview = SpecPreview {
                    technique,
                    pan: v(0.3, -0.6),
                    pitch: 0.5,
                    yaw: 0.2,
                    weights: true,
                    monochrome: true,
                    scale: 1.,
                    ..Default::default()
                };
                let size = SampleSize::new(tagRECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                })
                .unwrap();
                // SAFETY: this solid material has no pixel or relief pointers.
                let sample = unsafe { MaterialSample::borrow(&map) };
                let image = render_sample(sample, SampleView::from(&preview), size, 0.5, true);
                assert_eq!(image.len(), size.count);
                if technique >= 4 {
                    assert!(image.iter().all(|&px| px == (px & 255) * 0x010101));
                }
            }
        }
    }

    #[test]
    fn borrowed_texels_match_native_color_and_height() {
        let mut grid = [0xff13579b, 0xc0214365, 0x80112233, 0xff888888];
        let mut relief = [0, 255, 64, 192];
        let mut map = MaterialMap {
            color: 0x432111,
            pixels: grid.as_mut_ptr(),
            width: 2,
            height: 2,
            tile: v(3., 2.),
            angle: 0.65,
            offset: v(1., -3.),
            ..Default::default()
        };
        for pointer in [null_mut(), relief.as_mut_ptr()] {
            map.relief = pointer;
            let raw = &raw mut map;
            // SAFETY: the four-cell arrays live for all reads, and the
            // native sampling functions do not modify them or the map.
            let sample = unsafe { MaterialSample::borrow(&map) };
            for x in [-1.5, -0.15, 0., 0.75, 1.54, f64::INFINITY, f64::NAN] {
                let uv = v(x, 0.37);
                assert_eq!(sample.color(uv), unsafe { texture_color(raw, uv) });
                assert_eq!(sample.height(uv), unsafe { texture_height(raw, uv) });
            }
            let point = V3 {
                x: 0.5,
                y: 0.75,
                z: -3.,
            };
            let n = V3 {
                x: 0.,
                y: 1.,
                z: 0.,
            };
            let reference = map_uv(&map, point, n);
            let uv = sample.uv(point, n);
            assert_eq!((uv.x, uv.y), (reference.x, reference.y));
        }
    }

    #[test]
    fn texels_blend_and_wrap() {
        let pixels: [u32; 4] = [0xff000000, 0xffffffff, 0xffffffff, 0xff000000];
        let relief: [u8; 4] = [0, 255, 255, 0];
        let colors = Texels {
            data: &pixels[..],
            w: 2,
            h: 2,
        };
        let heights = Texels {
            data: &relief[..],
            w: 2,
            h: 2,
        };
        // Texel centers return the texel itself.
        assert_eq!(colors.color(v(0.25, 0.25)), 0xff000000);
        assert_eq!(colors.color(v(0.75, 0.25)), 0xffffffff);
        assert_eq!(heights.height(v(0.25, 0.75)), 1.0);
        // Coordinates wrap, including negative ones.
        assert_eq!(colors.color(v(-0.75, 1.25)), colors.color(v(0.25, 0.25)));
        // Between centers the result is the bilinear mix.
        assert_eq!(heights.height(v(0.5, 0.25)), 0.5);
    }

    #[test]
    fn maps_without_texels_use_their_flat_color() {
        let mut map = MaterialMap {
            color: 0x123456,
            ..Default::default()
        };
        // SAFETY: the map is live and has no buffers.
        unsafe {
            assert_eq!(texture_color(&mut map, v(0.3, 0.3)), 0xff123456);
            assert!((texture_height(&mut map, v(0.3, 0.3)) - luma(0x123456)).abs() < 1e-12);
        }
        let mut pixels = [0xff808080u32; 4];
        let mut relief = [64u8; 4];
        map.pixels = pixels.as_mut_ptr();
        map.relief = relief.as_mut_ptr();
        map.width = 2;
        map.height = 2;
        // SAFETY: both buffers hold `width * height` texels and outlive the calls.
        unsafe {
            assert_eq!(texture_color(&mut map, v(0.4, 0.9)), 0xff808080);
            assert_eq!(texture_color(&mut map, v(f64::NAN, 0.0)), 0xff123456);
            assert_eq!(texture_height(&mut map, v(0.4, 0.9)), 64.0 / 255.0);
            assert_eq!(texture_height(&mut map, v(0.0, f64::INFINITY)), 0.5);
        }
        assert!(unsafe { Texels::<u8>::from_raw(null_mut(), 2, 2) }.is_none());
        assert!(unsafe { Texels::from_raw(relief.as_ptr(), 0, 2) }.is_none());
    }
}

#[cfg(test)]
mod encoding_tests {
    use super::*;

    #[test]
    fn checked_strips_pack_bgr_and_reject_a_short_row() {
        let mut spec = ImageSpec::new(2, 1, PlanRef::empty()).unwrap();
        let bgra = [1, 2, 3, 255, 4, 5, 6, 128];
        let mut source = MemoryRows::new(&bgra, 2, 1).unwrap();
        assert!(spec.strips(&mut source, |n, stride, p| n == 1
            && stride == 6
            && p == [1, 2, 3, 4, 5, 6]));
        spec.alpha = true;
        assert!(spec.strips(&mut source, |n, stride, p| n == 1
            && stride == 8
            && p == bgra));
        assert!(source.rows(usize::MAX, 1).is_none());
        assert!(source.rows(0, usize::MAX).is_none());
        assert!(MemoryRows::new(&bgra, 3, 1).is_none());
        struct Short;
        impl RowSource for Short {
            fn rows(&mut self, _: usize, _: usize) -> Option<&[u8]> {
                Some(&[0; 7])
            }
        }
        assert!(!spec.strips(&mut Short, |_, _, _| panic!("short strip reached WIC")));
        assert!(!spec.strips(&mut source, |_, _, _| false));
        assert!(ImageSpec::new(0, 1, PlanRef::empty()).is_none());
        assert!(ImageSpec::new(16385, 1, PlanRef::empty()).is_none());
    }

    #[test]
    fn embedded_urls_match_the_windows_encoder_for_each_padding_length() {
        assert!(data_url(image_prefix(true), &[]).is_none());
        for n in [1, 2, 3, 4, 5, 6, 253, 254, 255, 256, 1024, 4097] {
            let mut input: Vec<_> = (0..n).map(|i| ((i * 53 + 19) % 256) as u8).collect();
            let mut buf = vec![0i8; n * 2 + 8];
            let mut count = buf.len() as u32;
            // SAFETY: Windows reads exactly n bytes, and receives the full
            // output capacity including the terminating byte.
            let ok = unsafe {
                CryptBinaryToStringA(
                    input.as_mut_ptr(),
                    n as u32,
                    0x4000_0001,
                    buf.as_mut_ptr(),
                    &mut count,
                )
            };
            assert_ne!(ok, 0);
            let url = data_url(image_prefix(false), &input).unwrap();
            let encoded = url.as_bytes().strip_prefix(image_prefix(false)).unwrap();
            assert_eq!(encoded, fixed_cstr(&buf).to_bytes());
            assert_eq!(image_bytes(url.as_bytes(), false).unwrap(), input);
        }
    }

    #[test]
    fn failed_or_canceled_strip_export_keeps_the_original_file() {
        let dir = std::env::temp_dir().join(format!(
            "oa-rows-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir(&dir).unwrap();
        let dest = dir.join("existing.png");
        std::fs::write(&dest, b"original").unwrap();
        use std::os::windows::ffi::OsStrExt;
        let path = DrawingPath::new(&dest.as_os_str().encode_wide().collect::<Vec<_>>()).unwrap();
        let mut source = MemoryRows::new(&[0; 16], 2, 2).unwrap();
        for format in [Format::Png, Format::Jpeg, Format::Webp] {
            let mut spec = ImageSpec::new(2, 2, PlanRef::empty()).unwrap();
            spec.format = format;
            let calls = std::cell::Cell::new(0);
            assert!(!save_strips(&path, spec, &mut source, || {
                let call = calls.get();
                calls.set(call + 1);
                call > 0
            }));
            assert_eq!(calls.get(), 2);
            assert_eq!(std::fs::read(&dest).unwrap(), b"original");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
            spec.width = 3;
            assert!(!save_strips(&path, spec, &mut source, || false));
            assert_eq!(std::fs::read(&dest).unwrap(), b"original");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        }
        std::fs::remove_file(dest).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

#[test]
fn nested_backdrop_decodes_preserve_the_newer_entry_and_invalidation() {
    clear_backdrop();
    let outer = BackdropRequest::read(b"first", false).unwrap();
    let result = outer.decode_with(|_, _| {
        let second = BackdropRequest::read(b"second", true)
            .unwrap()
            .decode_with(|_, _| None);
        assert_eq!(&*second.source, b"second");
        DecodedPicture::blank(2, 1)
    });
    let cached = BackdropRequest::read(b"second", true)
        .unwrap()
        .decode_with(|_, _| panic!("evicted nested request"));
    assert_eq!(&*cached.source, b"second");
    assert_eq!(result.image().unwrap().0.len(), 2);
    let request = BackdropRequest::read(b"third", false).unwrap();
    let _image = request.decode_with(|_, _| {
        clear_backdrop();
        None
    });
    assert!(BACKDROP.with_borrow(Option::is_none));
    assert!(BackdropRequest::read(&[], true).is_none());
}

#[test]
fn native_sky_retains_one_reference_until_released() {
    clear_backdrop();
    let request = BackdropRequest::read(b"green", false).unwrap();
    let data = request.decode_with(|_, _| {
        let mut picture = DecodedPicture::blank(1, 1)?;
        picture.pixels[0] = 0x00ff00;
        Some(picture)
    });
    let weak = Arc::downgrade(&data);
    let mut native = data.native(Sky::default());
    clear_backdrop();
    assert_eq!(weak.strong_count(), 1);
    assert_eq!((native.w, native.h), (1, 1));
    // SAFETY: native owns the reference transferred above. Its sole
    // pixel is readable until the first release clears the sky.
    unsafe {
        assert_eq!(*native.pixels, 0x00ff00);
        sky_free(&mut native);
        assert!(native.image.is_null() && native.pixels.is_null());
        sky_free(&mut native);
    }
    assert!(weak.upgrade().is_none());
}
