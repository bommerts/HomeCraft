use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgFactoryOps {
    pub reserved: [*mut c_void; 13],
    pub create_wic: unsafe extern "system" fn(
        *mut SvgFactory,
        *mut IWICBitmap,
        *mut D2D1_RENDER_TARGET_PROPERTIES,
        *mut *mut IUnknown,
    ) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgFactory {
    pub methods: *mut SvgFactoryOps,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgTargetOps {
    pub reserved: [*mut c_void; 30],
    pub transform: unsafe extern "system" fn(*mut SvgTarget, *mut D2D_MATRIX_3X2_F),
    pub reserved2: [*mut c_void; 16],
    pub clear: unsafe extern "system" fn(*mut SvgTarget, *mut _D3DCOLORVALUE),
    pub begin: unsafe extern "system" fn(*mut SvgTarget),
    pub end: unsafe extern "system" fn(*mut SvgTarget, *mut u64, *mut u64) -> i32,
    pub reserved3: [*mut c_void; 65],
    pub create_svg: unsafe extern "system" fn(
        *mut SvgTarget,
        *mut IStream,
        D2D_SIZE_F,
        *mut *mut IUnknown,
    ) -> i32,
    pub draw_svg: unsafe extern "system" fn(*mut SvgTarget, *mut IUnknown),
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgTarget {
    pub methods: *mut SvgTargetOps,
}
static iid_factory: _GUID = _GUID {
    Data1: 102048327u32,
    Data2: 28496u16,
    Data3: 18010u16,
    Data4: [146u8, 69u8, 17u8, 139u8, 253u8, 59u8, 96u8, 7u8],
};
static iid_context: _GUID = _GUID {
    Data1: 2016858696u32,
    Data2: 26828u16,
    Data3: 19958u16,
    Data4: [185u8, 232u8, 222u8, 153u8, 27u8, 246u8, 46u8, 183u8],
};
static iid_reader: _GUID = _GUID {
    Data1: 1920597121u32,
    Data2: 28829u16,
    Data3: 16533u16,
    Data4: [182u8, 61u8, 105u8, 254u8, 75u8, 13u8, 144u8, 48u8],
};
const MAX_SVG_BYTES: usize = 8 * 1024 * 1024;
const MAX_ELEMENTS: usize = 50_000;
const MAX_ATTRIBUTES: usize = 300_000;

// Only the numeric prefix is interpreted. Leave the unconsumed units
// (including a non-ASCII suffix) in the caller's original slice.
fn svg_number(units: &[u16]) -> Option<(f64, &[u16])> {
    let prefix: Vec<_> = units
        .iter()
        .copied()
        .take_while(|&u| u < 128)
        .map(|u| u as u8)
        .collect();
    let text = std::ffi::CString::new(prefix).ok()?;
    let (number, rest) = crate::units::numeric_prefix(&text)?;
    let consumed = text.as_bytes().len().checked_sub(rest.len())?;
    number
        .is_finite()
        .then_some((number, units.get(consumed..)?))
}

fn matches_ascii(units: &[u16], expected: &[u8]) -> bool {
    units.len() == expected.len()
        && units
            .iter()
            .zip(expected)
            .all(|(&u, b)| u8::try_from(u).is_ok_and(|c| c.eq_ignore_ascii_case(b)))
}

fn svg_length(units: &[u16]) -> f64 {
    let Some((x, mut suffix)) = svg_number(units) else {
        return 0.;
    };
    if x <= 0. {
        return 0.;
    }
    while let [9..=13 | 32, tail @ ..] = suffix {
        suffix = tail;
    }
    if suffix.is_empty() || matches_ascii(suffix, b"px") {
        return x;
    }
    for (unit, scale) in [
        (b"in", 96.),
        (b"cm", 96. / 2.54),
        (b"mm", 96. / 25.4),
        (b"pt", 96. / 72.),
        (b"pc", 16.),
    ] {
        if matches_ascii(suffix, unit) {
            return x * scale;
        }
    }
    0.
}

fn svg_box(mut units: &[u16]) -> Option<V> {
    let mut values = [0.; 4];
    for value in &mut values {
        while let [9 | 10 | 13 | 32 | 44, tail @ ..] = units {
            units = tail;
        }
        (*value, units) = svg_number(units)?;
        if value.abs() > 1e9 {
            return None;
        }
    }
    (values[2] > 0. && values[3] > 0.).then_some(v(values[2], values[3]))
}

#[derive(Copy, Clone)]
enum SvgAttribute {
    Link,
    Width,
    Height,
    ViewBox,
    Other,
}

impl SvgAttribute {
    fn classify(name: &[u16], root: bool) -> Self {
        if matches_ascii(name, b"href") {
            Self::Link
        } else if !root {
            Self::Other
        } else if name.iter().copied().eq("width".encode_utf16()) {
            Self::Width
        } else if name.iter().copied().eq("height".encode_utf16()) {
            Self::Height
        } else if name.iter().copied().eq("viewBox".encode_utf16()) {
            Self::ViewBox
        } else {
            Self::Other
        }
    }
}

#[derive(Default)]
struct Viewport {
    width: f64,
    height: f64,
    bounds: Option<V>,
    elements: usize,
    attributes: usize,
}

impl Viewport {
    fn element(&mut self, name: &[u16]) -> Option<()> {
        if self.elements >= MAX_ELEMENTS
            || (self.elements == 0 && !name.iter().copied().eq("svg".encode_utf16()))
            || matches_ascii(name, b"script")
            || matches_ascii(name, b"foreignObject")
        {
            return None;
        }
        self.elements += 1;
        Some(())
    }

    fn attribute(&mut self, kind: SvgAttribute, value: &[u16]) -> Option<()> {
        if self.attributes >= MAX_ATTRIBUTES {
            return None;
        }
        self.attributes += 1;
        match kind {
            SvgAttribute::Link => {
                if value
                    .iter()
                    .copied()
                    .find(|u| !matches!(u, 9 | 10 | 13 | 32))
                    != Some(35)
                {
                    return None;
                }
            }
            SvgAttribute::Width => self.width = svg_length(value),
            SvgAttribute::Height => self.height = svg_length(value),
            SvgAttribute::ViewBox => self.bounds = svg_box(value),
            SvgAttribute::Other => {}
        }
        Some(())
    }

    fn finish(self) -> Option<D2D_SIZE_F> {
        if self.elements == 0 {
            return None;
        }
        let (mut w, mut h) = (self.width, self.height);
        if let Some(bounds) = self.bounds {
            if w == 0. {
                w = if h != 0. {
                    h * bounds.x / bounds.y
                } else {
                    bounds.x
                };
            }
            if h == 0. {
                h = w * bounds.y / bounds.x;
            }
        }
        if w == 0. {
            w = 300.;
        }
        if h == 0. {
            h = 150.;
        }
        if !(0.001..=10_000_000.).contains(&w) || !(0.001..=10_000_000.).contains(&h) {
            return None;
        }
        Some(D2D_SIZE_F {
            width: w as f32,
            height: h as f32,
        })
    }
}

// The reader owns its current name and attribute storage. Every operation
// requires a new mutable borrow, so no slice can survive a cursor change.
struct SvgReader<'a> {
    reader: Com<IXmlReader>,
    _stream: &'a mut Com<IStream>,
}

enum XmlText {
    Name,
    Value,
}

impl<'a> SvgReader<'a> {
    fn open(stream: &'a mut Com<IStream>) -> Option<Self> {
        let mut raw = null_mut::<IXmlReader>();
        // SAFETY: XmlLite returns a reference to exactly the requested
        // interface. The stream owner keeps the COM apartment live.
        if unsafe { CreateXmlReader(&raw const iid_reader, (&raw mut raw).cast(), null_mut()) } < 0
        {
            return None;
        }
        let reader = unsafe { Com::from_raw(raw) }?;
        for (key, value) in [
            (
                XmlReaderProperty_DtdProcessing,
                DtdProcessing_Prohibit as i64,
            ),
            (XmlReaderProperty_MaxElementDepth, 64),
            (XmlReaderProperty_XmlResolver, 0),
        ] {
            // SAFETY: scalars and a null resolver only. Set all restrictions
            // before attaching the stream or reading any input.
            if unsafe { ((*(*raw).lpVtbl).SetProperty)(raw, key as u32, value) } < 0 {
                return None;
            }
        }
        // SAFETY: IStream has the IUnknown prefix. It outlives the reader.
        if unsafe { ((*(*raw).lpVtbl).SetInput)(raw, stream.ptr().cast()) } < 0 {
            return None;
        }
        Some(Self {
            reader,
            _stream: stream,
        })
    }

    fn text(&mut self, what: XmlText) -> Option<&[u16]> {
        let r = self.reader.ptr();
        let mut units = null_mut();
        let mut length = 0;
        // SAFETY: the reader is parked on an element or attribute and
        // returns its own immutable buffer plus a count in UTF-16 units.
        let status = unsafe {
            let get = match what {
                XmlText::Name => (*(*r).lpVtbl).GetLocalName,
                XmlText::Value => (*(*r).lpVtbl).GetValue,
            };
            get(r, &mut units, &mut length)
        };
        if status < 0 || length as usize > MAX_SVG_BYTES {
            return None;
        }
        if length == 0 {
            return Some(&[]);
        }
        if units.is_null() {
            return None;
        }
        // SAFETY: the exclusive borrow prevents any new reader operation
        // until the last use of this bounded slice.
        Some(unsafe { std::slice::from_raw_parts(units, length as usize) })
    }

    fn scan(mut self) -> Option<D2D_SIZE_F> {
        let mut viewport = Viewport::default();
        let r = self.reader.ptr();
        loop {
            let mut kind = 0;
            // SAFETY: XmlLite writes just one XmlNodeType into a local.
            match unsafe { ((*(*r).lpVtbl).Read)(r, &mut kind) } {
                0 => {}
                1 => return viewport.finish(),
                _ => return None,
            }
            if kind == XmlNodeType_ProcessingInstruction || kind == XmlNodeType_DocumentType {
                return None;
            }
            if kind != XmlNodeType_Element {
                continue;
            }
            viewport.element(self.text(XmlText::Name)?)?;
            // SAFETY: each cursor movement follows the end of the previous
            // name or value borrow. S_FALSE terminates an attribute list.
            let mut status = unsafe { ((*(*r).lpVtbl).MoveToFirstAttribute)(r) };
            while status == 0 {
                let key = SvgAttribute::classify(self.text(XmlText::Name)?, viewport.elements == 1);
                viewport.attribute(key, self.text(XmlText::Value)?)?;
                status = unsafe { ((*(*r).lpVtbl).MoveToNextAttribute)(r) };
            }
            if status != 1 || unsafe { ((*(*r).lpVtbl).MoveToElement)(r) } < 0 {
                return None;
            }
        }
    }
}

fn svg_viewport(stream: &mut Com<IStream>) -> Option<D2D_SIZE_F> {
    let viewport = SvgReader::open(stream)?.scan()?;
    rewind(stream)?;
    Some(viewport)
}

#[cfg(test)]
mod viewport_tests {
    use super::*;
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    #[test]
    fn viewport_dimensions_cover_units_exponents_and_missing_lengths() {
        for size in [
            "96", "96 PX", "1in", "2.54Cm", "25.4mm", "72pt", "6pc", "9.6e+1",
        ] {
            assert!((svg_length(&wide(size)) - 96.).abs() < 1e-9, "{size}");
        }
        for size in [
            "",
            "-1",
            "0",
            "NaN",
            "inf",
            "13%",
            "6rem",
            "10px ",
            "42\u{00a0}",
            "1e+800px",
        ] {
            assert_eq!(svg_length(&wide(size)), 0., "{size}");
        }
        let mut v = Viewport::default();
        assert!(Viewport::default().finish().is_none());
        v.element(&wide("svg")).unwrap();
        v.attribute(SvgAttribute::Height, &wide("12px")).unwrap();
        v.attribute(SvgAttribute::ViewBox, &wide("-4,5e0, 60, 24"))
            .unwrap();
        let size = v.finish().unwrap();
        assert_eq!((size.width, size.height), (30., 12.));
        for dimensions in [
            "",
            "0 0 4",
            "0 0 -1 2",
            "0 0 10 0",
            "0 NaN 1 1",
            "1.1e9 0 4 4",
        ] {
            assert!(svg_box(&wide(dimensions)).is_none());
        }
    }

    #[test]
    fn viewport_restricts_elements_and_only_allows_local_references() {
        let mut view = Viewport::default();
        assert!(view.element(&wide("SVG")).is_none());
        view.element(&wide("svg")).unwrap();
        for name in ["ScRiPt", "foreignOBJECT"] {
            assert!(view.element(&wide(name)).is_none());
        }
        let link = SvgAttribute::classify(&wide("HREF"), false);
        view.attribute(link, &wide(" \t\r\n#id")).unwrap();
        for reference in [
            "",
            "  ",
            "f.svg#id",
            "file:///file.svg",
            "\nhttps://example.org/icon",
        ] {
            assert!(view.attribute(link, &wide(reference)).is_none());
        }
        view.attributes = MAX_ATTRIBUTES;
        assert!(view.attribute(SvgAttribute::Other, &[]).is_none());
        view.elements = MAX_ELEMENTS;
        assert!(view.element(&wide("g")).is_none());
        view.width = 10_000_001.;
        assert!(view.finish().is_none());
    }
}

// A bitmap owns its WIC reference and borrows the factory's apartment.
// The same dimensions govern target creation, drawing and every read.
struct VectorBitmap<'a> {
    bitmap: Com<IWICBitmap>,
    _factory: ComRef<'a, IWICImagingFactory>,
    width: i32,
    height: i32,
}

fn tile_stride(width: i32, height: i32, rect: WICRect, pixels: usize) -> Option<u32> {
    if rect.X < 0
        || rect.Y < 0
        || rect.Width <= 0
        || rect.Height <= 0
        || rect.X.checked_add(rect.Width)? > width
        || rect.Y.checked_add(rect.Height)? > height
        || (rect.Width as usize).checked_mul(rect.Height as usize)? != pixels
    {
        return None;
    }
    u32::try_from(rect.Width).ok()?.checked_mul(4)
}

impl<'a> VectorBitmap<'a> {
    fn new(factory: ComRef<'a, IWICImagingFactory>, width: i32, height: i32) -> Option<Self> {
        // A picture is at most 4096 square. The largest 1024-icon sheet
        // is 24 by 43 cells of 192 pixels each.
        if !(1..=4608).contains(&width) || !(1..=8256).contains(&height) {
            return None;
        }
        let f = factory.ptr();
        let mut bitmap = null_mut();
        // SAFETY: the factory and its apartment outlive this bitmap. The
        // output is a new owned reference in premultiplied BGRA format.
        let status = unsafe {
            ((*(*f).lpVtbl).CreateBitmap)(
                f,
                width as u32,
                height as u32,
                &raw const GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
                &mut bitmap,
            )
        };
        if status < 0 {
            return None;
        }
        let bitmap = unsafe { Com::from_raw(bitmap) }?;
        Some(Self {
            bitmap,
            _factory: factory,
            width,
            height,
        })
    }

    fn copy(&self, mut rect: WICRect, pixels: &mut [u32]) -> Option<()> {
        let stride = tile_stride(self.width, self.height, rect, pixels.len())?;
        let bytes = u32::try_from(std::mem::size_of_val(pixels)).ok()?;
        let bitmap = self.bitmap.ptr();
        // SAFETY: the checked, in-bounds rectangle exactly fills the
        // exclusive output slice. WIC finishes copying before returning.
        let status = unsafe {
            ((*(*bitmap).lpVtbl).CopyPixels)(
                bitmap,
                &mut rect,
                stride,
                bytes,
                pixels.as_mut_ptr().cast(),
            )
        };
        (status >= 0).then_some(())
    }

    fn render(&mut self, src: &mut Com<IStream>, size: D2D_SIZE_F, shift: f32) -> Option<()> {
        if !size.width.is_finite()
            || size.width <= 0.
            || !size.height.is_finite()
            || size.height <= 0.
            || !shift.is_finite()
        {
            return None;
        }
        let mut props = D2D1_RENDER_TARGET_PROPERTIES {
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        };
        props.pixelFormat.format = DXGI_FORMAT_B8G8R8A8_UNORM;
        props.pixelFormat.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
        let mut factory = null_mut::<SvgFactory>();
        // SAFETY: iid_factory identifies ID2D1Factory. The local vtable
        // declaration includes its CreateWicBitmapRenderTarget slot.
        if unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &raw const iid_factory,
                null_mut(),
                (&raw mut factory).cast(),
            )
        } < 0
        {
            return None;
        }
        let factory = unsafe { Com::from_raw(factory) }?;
        let f = factory.ptr();
        let mut target = null_mut();
        // SAFETY: the owned PBGRA bitmap, factory and properties stay live.
        if unsafe { ((*(*f).methods).create_wic)(f, self.bitmap.ptr(), &mut props, &mut target) }
            < 0
        {
            return None;
        }
        let target = unsafe { Com::from_raw(target) }?;
        let p = target.ptr();
        let mut context = null_mut::<SvgTarget>();
        // SAFETY: QueryInterface supplies the ID2D1DeviceContext5 vtable
        // with the SVG slots. Keep this reference separate from target.
        if unsafe {
            ((*(*p).lpVtbl).QueryInterface)(p, &raw const iid_context, (&raw mut context).cast())
        } < 0
        {
            return None;
        }
        let context = unsafe { Com::from_raw(context) }?;
        let ctx = context.ptr();
        let mut doc = null_mut();
        // SAFETY: the stream remains borrowed through rendering. A
        // successful call transfers a document reference to this scope.
        if unsafe { ((*(*ctx).methods).create_svg)(ctx, src.ptr(), size, &mut doc) } < 0 {
            return None;
        }
        let doc = unsafe { Com::from_raw(doc) }?;
        let mut transform = D2D_MATRIX_3X2_F {
            anon: D2D_MATRIX_3X2_FPart0 {
                m: [
                    [self.width as f32 / size.width, 0.],
                    [0., self.height as f32 / size.height],
                    [shift, shift],
                ],
            },
        };
        // SAFETY: this scope exclusively owns the context, target and
        // document. No fallible Rust work can interrupt BeginDraw/EndDraw.
        let status = unsafe {
            ((*(*ctx).methods).begin)(ctx);
            ((*(*ctx).methods).clear)(ctx, null_mut());
            ((*(*ctx).methods).transform)(ctx, &mut transform);
            ((*(*ctx).methods).draw_svg)(ctx, doc.ptr());
            ((*(*ctx).methods).end)(ctx, null_mut(), null_mut())
        };
        (status >= 0).then_some(())
    }
}

#[test]
fn svg_readback_requires_an_exact_slice_and_an_in_bounds_rectangle() {
    let tile = WICRect {
        X: 8,
        Y: 12,
        Width: 4,
        Height: 8,
    };
    assert_eq!(tile_stride(12, 20, tile, 32), Some(16));
    for invalid in [
        WICRect { X: -1, ..tile },
        WICRect { Width: -1, ..tile },
        WICRect { Y: 13, ..tile },
        WICRect {
            X: i32::MAX,
            ..tile
        },
        WICRect {
            Height: i32::MAX,
            ..tile
        },
    ] {
        assert!(tile_stride(12, 20, invalid, 32).is_none());
    }
    assert!(tile_stride(12, 20, tile, 31).is_none());
    assert!(tile_stride(12, 20, tile, 33).is_none());
}

/// # Safety
/// The factory and path must be valid on this thread. Successful calls
/// transfer the pixel allocation to the C caller through distinct outputs.
#[no_mangle]
pub unsafe extern "C" fn svg_picture(
    factory: *mut IWICImagingFactory,
    path: *mut u16,
    limit: i32,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    // SAFETY: borrow both inputs for this call, without transferring
    // the caller's reference to the imaging factory.
    let Some(factory) = (unsafe { ComRef::from_raw(factory) }) else {
        return false;
    };
    let path = unsafe { crate::files::wide_units(path) };
    let Some(image) = svg_pixels(factory, path, limit) else {
        return false;
    };
    unsafe { image.write_native(pixels, width, height) }
}

fn unpremultiply(pixels: &mut [[u8; 4]]) {
    for pixel in pixels {
        let alpha = u32::from(pixel[3]);
        if alpha != 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

#[test]
fn svg_colors_preserve_transparent_and_opaque_pixels() {
    let mut pixels = [
        [33, 22, 11, 0],
        [64, 32, 128, 128],
        [123, 45, 6, 255],
        [200, 255, 222, 1],
    ];
    unpremultiply(&mut pixels);
    assert_eq!(
        pixels,
        [
            [33, 22, 11, 0],
            [128, 64, 255, 128],
            [123, 45, 6, 255],
            [255, 255, 255, 1]
        ]
    );
}

pub(crate) fn svg_pixels(
    factory: ComRef<'_, IWICImagingFactory>,
    path: &[u16],
    limit: i32,
) -> Option<DecodedPicture> {
    if path.is_empty() || path.len() >= 32768 || path.contains(&0) || !(1..=4096).contains(&limit) {
        return None;
    }
    let mut name = path.to_vec();
    name.push(0);
    let mut src = null_mut();
    // SAFETY: the path is terminated and the shell returns a read-only
    // stream. Deny writers until inspection and drawing are both complete.
    if unsafe { SHCreateStreamOnFileEx(name.as_mut_ptr(), 32, 0, 0, null_mut(), &mut src) } < 0 {
        return None;
    }
    let mut src = unsafe { Com::from_raw(src) }?;
    let p = src.ptr();
    let mut stat = std::mem::MaybeUninit::<tagSTATSTG>::uninit();
    // SAFETY: Stat fills STATSTG on success. NONAME requests no allocated
    // string. Only the file-size field of this output is read.
    if unsafe { ((*(*p).lpVtbl).Stat)(p, stat.as_mut_ptr(), STATFLAG_NONAME as u32) } < 0 {
        return None;
    }
    let bytes = unsafe { (*stat.as_ptr()).cbSize.QuadPart };
    if !(1..=MAX_SVG_BYTES as u64).contains(&bytes) {
        return None;
    }
    let size = svg_viewport(&mut src)?;
    let scale = (f64::from(limit) / f64::from(size.width.max(size.height))).min(1.);
    let w = (f64::from(size.width) * scale).round().max(1.) as i32;
    let h = (f64::from(size.height) * scale).round().max(1.) as i32;
    let mut image = DecodedPicture::blank(w, h)?;
    let mut target = VectorBitmap::new(factory, w, h)?;
    target.render(&mut src, size, 0.)?;
    target.copy(
        WICRect {
            X: 0,
            Y: 0,
            Width: w,
            Height: h,
        },
        &mut image.pixels,
    )?;
    unpremultiply(image.colors());
    Some(image)
}

// Direct2D's SVG subset omits text. Only our embedded icon sheet uses
// these short labels and this fixed attribute order. Imported drawings
// always go through XmlLite.
#[derive(Debug, PartialEq)]
struct IconCaption<'a> {
    x: f64,
    y: f64,
    size: f64,
    weight: i32,
    family: &'a str,
    color: &'a str,
    label: &'a str,
}

impl<'a> IconCaption<'a> {
    fn parse(tag: &'a str) -> Option<Self> {
        let (x, rest) = tag.strip_prefix("<text x=\"")?.split_once("\" y=\"")?;
        let (y, rest) = rest.split_once("\" font-family=\"")?;
        let (family, rest) = rest.split_once("\" font-size=\"")?;
        let (size, rest) = rest.split_once("\" font-weight=\"")?;
        let (weight, rest) = rest.split_once("\" text-anchor=\"middle\" fill=\"")?;
        let (color, label) = rest.split_once("\" stroke=\"none\">")?;
        let x = x.parse::<f64>().ok()?;
        let y = y.parse::<f64>().ok()?;
        let size = size.parse::<f64>().ok()?;
        let weight = weight.parse().ok()?;
        if !(-100.0..=100.).contains(&x)
            || !(-100.0..=100.).contains(&y)
            || !(size > 0. && size <= 100.)
            || !(1..=31).contains(&family.len())
            || family.contains(['"', '\0'])
            || !(1..=31).contains(&label.len())
            || label.contains(['<', '\0'])
            || !matches!(color.len(), 4 | 7)
            || !color
                .strip_prefix('#')?
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            x,
            y,
            size,
            weight,
            family,
            color,
            label,
        })
    }

    fn outline(&self, dc: &mut gdi::MemoryDc) -> Option<String> {
        let mut font = tagLOGFONTW {
            lfHeight: -1024,
            lfWeight: self.weight,
            lfCharSet: 1,
            lfOutPrecision: 7,
            lfQuality: 4,
            ..Default::default()
        };
        for (to, from) in font.lfFaceName.iter_mut().zip(self.family.encode_utf16()) {
            *to = from;
        }
        let label: Vec<_> = self.label.encode_utf16().collect();
        let points = dc.glyph_outline(font, &label)?;
        self.path(&points)
    }

    fn path(&self, points: &[(tagPOINT, u8)]) -> Option<String> {
        use std::fmt::Write;
        if !(1..=4096).contains(&points.len()) {
            return None;
        }
        let mut path = String::new();
        path.try_reserve_exact(256 + 32 * points.len()).ok()?;
        write!(path, "<path fill=\"{}\" stroke=\"none\" transform=\"translate({:.5} {:.5}) scale({:.9})\" d=\"",
            self.color, self.x, self.y, self.size/1024.).ok()?;
        let mut curve = 0;
        for &(position, kind) in points {
            let command = match kind & !1 {
                6 if curve == 0 => 'M',
                2 if curve == 0 => 'L',
                4 => {
                    let start = curve == 0;
                    curve = (curve + 1) % 3;
                    if start {
                        'C'
                    } else {
                        ' '
                    }
                }
                _ => return None,
            };
            write!(path, "{command}{} {}", position.x, position.y).ok()?;
            if kind & 1 != 0 {
                if curve != 0 {
                    return None;
                }
                path.push('Z');
            }
        }
        if curve != 0 {
            return None;
        }
        path.push_str("\"/>");
        Some(path)
    }
}

fn dark_ink(data: &mut [u8]) {
    const PALETTE: [(&[u8; 7], &[u8; 7]); 8] = [
        (b"#3a3f46", b"#d9dde2"),
        (b"#6c737c", b"#a6adb5"),
        (b"#ffffff", b"#474b51"),
        (b"#dde1e6", b"#5a6068"),
        (b"#c6e6fa", b"#4f7894"),
        (b"#a8cdf4", b"#4d7aa8"),
        (b"#c7c3b8", b"#8d8a82"),
        (b"#334155", b"#d9dde2"),
    ];
    for part in data.rsplit_mut(|b| *b == b'"').skip(1) {
        if let Some(color) = part.last_chunk_mut::<7>() {
            if let Some((_, ink)) = PALETTE.iter().find(|(key, _)| *key == color) {
                color.copy_from_slice(*ink);
            }
        }
    }
}

const MAX_ICON_BYTES: usize = 1024 * 1024;

fn icon_markup(
    data: &mut [u8],
    dark: bool,
    mut write: impl FnMut(&[u8]) -> Option<()>,
) -> Option<()> {
    if !(1..=MAX_ICON_BYTES).contains(&data.len()) || data.contains(&0) {
        return None;
    }
    if dark {
        dark_ink(data);
    }
    let mut content = std::str::from_utf8(data).ok()?;
    let mut dc = gdi::MemoryDc::screen()?;
    let mut captions = 0;
    while let Some(start) = content.find("<text ") {
        captions += 1;
        if captions > 512 {
            return None;
        }
        let (plain, next) = content.split_at(start);
        let (tag, rest) = next.split_once("</text>")?;
        let caption = IconCaption::parse(tag)?;
        write(plain.as_bytes())?;
        write(caption.outline(&mut dc)?.as_bytes())?;
        content = rest;
    }
    write(content.as_bytes())
}

fn rewind(stream: &mut Com<IStream>) -> Option<()> {
    let p = stream.ptr();
    // SAFETY: the stream is live on this thread. Seek to the beginning
    // without requesting an output position.
    let status = unsafe {
        ((*(*p).lpVtbl).Seek)(
            p,
            _LARGE_INTEGER { QuadPart: 0 },
            STREAM_SEEK_SET as u32,
            null_mut(),
        )
    };
    (status >= 0).then_some(())
}

fn write_icon(stream: &mut Com<IStream>, bytes: &[u8]) -> Option<()> {
    if bytes.is_empty() {
        return Some(());
    }
    if bytes.len() > MAX_ICON_BYTES {
        return None;
    }
    let p = stream.ptr();
    let count = u32::try_from(bytes.len()).ok()?;
    let mut written = 0;
    // SAFETY: IStream::Write reads exactly this slice synchronously, and
    // reports the accepted byte count in a separate local.
    let status =
        unsafe { ((*(*p).lpVtbl).Write)(p, bytes.as_ptr().cast_mut().cast(), count, &mut written) };
    (status >= 0 && written == count).then_some(())
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    const SAMPLE: &str = "<text x=\"10\" y=\"13.5\" font-family=\"Segoe UI\" font-size=\"7\" font-weight=\"800\" text-anchor=\"middle\" fill=\"#3a3f46\" stroke=\"none\">ft²";

    #[test]
    fn checked_icon_captions_preserve_coordinates_and_curve_groups() {
        let caption = IconCaption::parse(SAMPLE).unwrap();
        assert_eq!(caption.label, "ft²");
        let p = tagPOINT { x: 1, y: -2 };
        let points = [6, 2, 4, 4, 5].map(|k| (p, k));
        assert_eq!(caption.path(&points).as_deref(), Some("<path fill=\"#3a3f46\" stroke=\"none\" transform=\"translate(10.00000 13.50000) scale(0.006835938)\" d=\"M1 -2L1 -2C1 -2 1 -2 1 -2Z\"/>"));
        assert!(caption.path(&points[..4]).is_none());
        assert!(caption.path(&[(p, 6), (p, 1)]).is_none());
        assert!(caption.path(&vec![(p, 2); 4097]).is_none());
    }

    #[test]
    fn embedded_icon_captions_support_short_and_full_hex_colors() {
        let source = include_str!("../native/icons.svg");
        let mut colors = std::collections::HashSet::new();
        for (start, _) in source.match_indices("<text ") {
            let (tag, _) = source[start..].split_once("</text>").unwrap();
            let caption = IconCaption::parse(tag).unwrap();
            colors.insert(caption.color.len());
        }
        assert!(colors.contains(&4) && colors.contains(&7));
    }

    #[test]
    fn icons_require_bounded_complete_fields() {
        for (from, to) in [
            ("10", "NaN"),
            ("10", "-101"),
            ("13.5", "inf"),
            ("7\"", "0\""),
            ("ft²", ""),
            ("Segoe UI", ""),
            ("#3a3f46", "#aaaaag"),
            ("800", "999999999999"),
            ("ft²", "a\0b"),
        ] {
            assert!(IconCaption::parse(&SAMPLE.replace(from, to)).is_none());
        }
        assert!(IconCaption::parse(&SAMPLE.replace("ft²", &"x".repeat(32))).is_none());
        let mut bad = b"<svg><text no end".to_vec();
        assert!(icon_markup(&mut bad, false, |_| Some(())).is_none());
        assert!(icon_markup(&mut [0xff], false, |_| Some(())).is_none());
        assert!(icon_markup(&mut vec![b'x'; MAX_ICON_BYTES + 1], false, |_| Some(())).is_none());
    }

    #[test]
    fn icon_substitution_uses_entire_color_and_propagates_short_writes() {
        let mut data = b"x=\"#ffffff\" y=\"#ffffff00\" z=\"#a8cdf4\"".to_vec();
        dark_ink(&mut data);
        assert_eq!(&data, b"x=\"#474b51\" y=\"#ffffff00\" z=\"#4d7aa8\"");
        let mut text = format!("<svg>{SAMPLE}</text></svg>").into_bytes();
        let mut calls = 0;
        assert!(icon_markup(&mut text, true, |bytes| {
            calls += 1;
            if calls == 2 {
                assert!(bytes.starts_with(b"<path fill=\"#d9dde2\""));
                return None;
            }
            Some(())
        })
        .is_none());
        assert_eq!(calls, 2);
    }
}

/// # Safety
/// Run on the desktop thread with the embedded icon resource loaded. A
/// non-null output must have space for count * px * px BGRA pixels.
#[no_mangle]
pub unsafe extern "C" fn paint_icon_sheet(n: i32, px: i32, dark: bool, icons: *mut u8) -> bool {
    if icons.is_null() {
        return false;
    }
    let Some(pixels) = (unsafe { render_icon_sheet(n, px, dark) }) else {
        return false;
    };
    // The C buffer can be unaligned or uninitialized. Never use it as a u32 slice.
    unsafe {
        std::ptr::copy_nonoverlapping(pixels.as_ptr().cast::<u8>(), icons, pixels.len() * 4);
    }
    true
}

pub(crate) fn icon_pixel_count(n: i32, px: i32) -> Option<usize> {
    if !(1..=1024).contains(&n) || !(8..=96).contains(&px) {
        return None;
    }
    Some(n as usize * px as usize * px as usize)
}

/// # Safety
/// The handle is the editor's live resource module, or null to use the
/// executable. Windows retains the resource only while the module lives.
unsafe fn icon_resource(module: *mut c_void) -> Option<Vec<u8>> {
    // SAFETY: the two low integer pointers denote resource IDs. These
    // handles belong to the same live module and require no manual free.
    let res = unsafe { FindResourceW(module, 103usize as *mut u16, 10usize as *mut u16) };
    if res.is_null() {
        return None;
    }
    let len = unsafe { SizeofResource(module, res) } as usize;
    if !(1..=MAX_ICON_BYTES).contains(&len) {
        return None;
    }
    let loaded = unsafe { LoadResource(module, res) };
    if loaded.is_null() {
        return None;
    }
    let data = unsafe { LockResource(loaded) }.cast::<u8>();
    if data.is_null() {
        return None;
    }
    // SAFETY: SizeofResource bounds this exact locked resource. Copy it
    // before any COM or drawing calls can dispatch nested window messages.
    Some(unsafe { std::slice::from_raw_parts(data, len) }.to_vec())
}

/// # Safety
/// The editor thread must have a live module instance for icon resources.
pub(crate) unsafe fn render_icon_sheet(n: i32, px: i32, dark: bool) -> Option<Vec<u32>> {
    if !on_editor_thread() {
        return None;
    }
    let len = icon_pixel_count(n, px)?;
    let mut markup = unsafe { icon_resource(app().instance.get()) }?;
    let mut pixels = Vec::<u32>::new();
    pixels.try_reserve_exact(len).ok()?;
    pixels.resize(len, 0);
    const COLUMNS: i32 = 24;
    let rows = (n + COLUMNS - 1) / COLUMNS;
    let _apartment = ComApartment::try_single_threaded()?;
    // SAFETY: the memory stream transfers one reference on this thread.
    // All COM owners are dropped before the apartment guard.
    let mut src = unsafe { Com::from_raw(SHCreateMemStream(null_mut(), 0)) }?;
    icon_markup(&mut markup, dark, |bytes| write_icon(&mut src, bytes))?;
    rewind(&mut src)?;
    let factory = unsafe { imaging_factory() }?;
    let size = D2D_SIZE_F {
        width: COLUMNS as f32 * 40.,
        height: rows as f32 * 40.,
    };
    let mut bitmap = VectorBitmap::new(factory.lend(), COLUMNS * 2 * px, rows * 2 * px)?;
    bitmap.render(&mut src, size, if px & 1 != 0 { -0.5 } else { 0. })?;
    for (i, icon) in pixels.chunks_exact_mut((px * px) as usize).enumerate() {
        let i = i as i32;
        let region = WICRect {
            X: (i % COLUMNS) * 2 * px + px / 2,
            Y: (i / COLUMNS) * 2 * px + px / 2,
            Width: px,
            Height: px,
        };
        bitmap.copy(region, icon)?;
    }
    Some(pixels)
}
