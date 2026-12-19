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
unsafe fn svg_length(s: *mut u16) -> f64 {
    let mut end: *mut u16 = null_mut::<u16>();
    let x: f64 = wcstod(s, &raw mut end);
    if (end == s || !(x > 0.0f64) || !(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)) {
        return 0.0f64;
    }
    while iswctype(*end, 8u16) != 0 {
        end = end.add(1);
    }
    if (*end) == 0 || _wcsicmp(end, wide_ptr!("px")) == 0 {
        return x;
    }
    if _wcsicmp(end, wide_ptr!("in")) == 0 {
        return x * 96.0f64;
    }
    if _wcsicmp(end, wide_ptr!("cm")) == 0 {
        return x * (96.0f64 / 2.54f64);
    }
    if _wcsicmp(end, wide_ptr!("mm")) == 0 {
        return x * (96.0f64 / 25.4f64);
    }
    if _wcsicmp(end, wide_ptr!("pt")) == 0 {
        return x * (96.0f64 / 72.0f64);
    }
    if _wcsicmp(end, wide_ptr!("pc")) == 0 {
        return x * 16.0f64;
    }
    return 0.0f64;
}

unsafe fn svg_box(mut s: *mut u16) -> V {
    let mut values: [f64; 4] = [0.0; 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                {
                    let place = &raw mut s;
                    *place = (*place).offset(wcsspn(s, wide_ptr!(" \t\r\n,")) as isize);
                    *place
                };
                let mut end: *mut u16 = null_mut::<u16>();
                values[i as usize] = wcstod(s, &raw mut end);
                if (end == s
                    || !(fpclassify(2, 1, -1i32, -2i32, 0, values[i as usize] as f64) <= 0)
                    || fabs(values[i as usize]) > 1000000000.0f64)
                {
                    return v(0.0f64, 0.0f64);
                }
                s = end;
            }
            i += 1;
        }
    }
    return if values[2] > 0.0f64 && values[3] > 0.0f64 {
        v(values[2], values[3])
    } else {
        v(0.0f64, 0.0f64)
    };
}

/* Read the outer drawing size before allocating any bitmap. Do not
resolve external files, process DTDs, or load active content. */

unsafe fn svg_viewport(src: *mut IStream, size: *mut D2D_SIZE_F) -> bool {
    let mut reader: *mut IXmlReader = null_mut::<IXmlReader>();
    if (CreateXmlReader(
        &raw const iid_reader,
        &raw mut reader as *mut *mut c_void,
        null_mut::<IMalloc>(),
    ) < 0)
    {
        return false;
    }
    let mut valid: bool = (((*(*reader).lpVtbl).SetProperty)(
        reader,
        XmlReaderProperty_DtdProcessing as u32,
        DtdProcessing_Prohibit as i64,
    ) >= 0
        && ((*(*reader).lpVtbl).SetProperty)(
            reader,
            XmlReaderProperty_MaxElementDepth as u32,
            64i64,
        ) >= 0
        && ((*(*reader).lpVtbl).SetProperty)(reader, XmlReaderProperty_XmlResolver as u32, 0i64)
            >= 0
        && ((*(*reader).lpVtbl).SetInput)(reader, src as *mut IUnknown) >= 0);
    let mut type_: i32 = 0;
    let mut hr: i32 = 0;
    let mut w: f64 = 0.0f64;
    let mut h: f64 = 0.0f64;
    let mut box_: V = V::default();
    let mut elements: i32 = 0;
    let mut attrs: i32 = 0;
    'cycle1: while ((valid as i32) != 0 && {
        let value = ((*(*reader).lpVtbl).Read)(reader, &raw mut type_);
        hr = value;
        value
    } == 0)
    {
        if type_ == XmlNodeType_ProcessingInstruction || type_ == XmlNodeType_DocumentType {
            valid = false;
            break 'cycle1;
        }
        if type_ != XmlNodeType_Element {
            {
                continue 'cycle1;
            }
        }
        let mut name: *mut u16 = null_mut::<u16>();
        let mut value: *mut u16 = null_mut::<u16>();
        if {
            elements += 1;
            elements
        } > 50000
            || ((*(*reader).lpVtbl).GetLocalName)(reader, &raw mut name, null_mut::<u32>()) < 0
            || (elements == 1 && wcscmp(name, wide_ptr!("svg")) != 0)
            || _wcsicmp(name, wide_ptr!("script")) == 0
            || _wcsicmp(name, wide_ptr!("foreignObject")) == 0
        {
            valid = false;
            break 'cycle1;
        }
        hr = ((*(*reader).lpVtbl).MoveToFirstAttribute)(reader);
        'cycle2: while hr == 0 {
            if {
                attrs += 1;
                attrs
            } > 300000
                || ((*(*reader).lpVtbl).GetLocalName)(reader, &raw mut name, null_mut::<u32>()) < 0
                || ((*(*reader).lpVtbl).GetValue)(reader, &raw mut value, null_mut::<u32>()) < 0
            {
                valid = false;
                break 'cycle2;
            }
            if _wcsicmp(name, wide_ptr!("href")) == 0
                && (*value.offset(wcsspn(value, wide_ptr!(" \t\r\n")) as isize) as i32) != 35
            {
                valid = false;
                break 'cycle2;
            }
            if elements == 1 {
                if wcscmp(name, wide_ptr!("width")) == 0 {
                    w = svg_length(value);
                } else if wcscmp(name, wide_ptr!("height")) == 0 {
                    h = svg_length(value);
                } else if wcscmp(name, wide_ptr!("viewBox")) == 0 {
                    box_ = svg_box(value);
                }
            }
            hr = ((*(*reader).lpVtbl).MoveToNextAttribute)(reader);
        }
        if hr < 0 || ((*(*reader).lpVtbl).MoveToElement)(reader) < 0 {
            valid = false;
        }
    }
    ((*(*reader).lpVtbl).Release)(reader);
    if !valid || hr != 1 || elements == 0 {
        return false;
    }
    if box_.x > 0.0f64 && box_.y > 0.0f64 {
        if w == 0.0 {
            w = if h != 0.0 {
                ((h * box_.x) / box_.y)
            } else {
                box_.x
            };
        }
        if h == 0.0 {
            h = (w * box_.y) / box_.x;
        }
    }
    if w == 0.0 {
        w = 300.0f64;
    }
    if h == 0.0 {
        h = 150.0f64;
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (w + h) as f64) <= 0)
        || fmax(w, h) > 10000000.0f64
        || fmin(w, h) < 0.001f64)
    {
        return false;
    }
    (*size).width = w as f32;
    (*size).height = h as f32;
    return (((*(*src).lpVtbl).Seek)(
        src,
        zeroed::<_LARGE_INTEGER>(),
        STREAM_SEEK_SET as u32,
        null_mut::<_ULARGE_INTEGER>(),
    ) >= 0);
}

unsafe fn draw_vector(
    bitmap: *mut IWICBitmap,
    src: *mut IStream,
    size: D2D_SIZE_F,
    w: i32,
    h: i32,
    shift: f32,
) -> bool {
    let mut factory: *mut SvgFactory = null_mut::<SvgFactory>();
    let mut t: *mut SvgTarget = null_mut::<SvgTarget>();
    let mut target: *mut IUnknown = null_mut::<IUnknown>();
    let mut doc: *mut IUnknown = null_mut::<IUnknown>();
    let mut p: D2D1_RENDER_TARGET_PROPERTIES = D2D1_RENDER_TARGET_PROPERTIES::default();
    p.pixelFormat.format = DXGI_FORMAT_B8G8R8A8_UNORM;
    p.pixelFormat.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
    p.dpiX = {
        let value = 96.0f32;
        p.dpiY = value;
        value
    };
    let mut ok: bool = (D2D1CreateFactory(
        D2D1_FACTORY_TYPE_SINGLE_THREADED,
        &raw const iid_factory,
        null_mut::<D2D1_FACTORY_OPTIONS>(),
        &raw mut factory as *mut *mut c_void,
    ) >= 0
        && ((*(*factory).methods).create_wic)(factory, bitmap, &raw mut p, &raw mut target) >= 0
        && ((*(*target).lpVtbl).QueryInterface)(
            target,
            &raw const iid_context,
            &raw mut t as *mut *mut c_void,
        ) >= 0
        && ((*(*t).methods).create_svg)(t, src, size, &raw mut doc) >= 0);
    if ok {
        let mut transform: D2D_MATRIX_3X2_F = zeroed::<D2D_MATRIX_3X2_F>();
        transform.anon.second._11 = (w as f32) / size.width;
        transform.anon.second._22 = (h as f32) / size.height;
        transform.anon.second._31 = {
            let value = shift;
            transform.anon.second._32 = value;
            value
        };
        ((*(*t).methods).begin)(t);
        ((*(*t).methods).clear)(t, null_mut::<_D3DCOLORVALUE>());
        ((*(*t).methods).transform)(t, &raw mut transform);
        ((*(*t).methods).draw_svg)(t, doc);
        ok = ((*(*t).methods).end)(t, null_mut::<u64>(), null_mut::<u64>()) >= 0;
    }
    if !doc.is_null() {
        ((*(*doc).lpVtbl).Release)(doc);
    }
    if !t.is_null() {
        ((*(*(t as *mut IUnknown)).lpVtbl).Release)(t as *mut IUnknown);
    }
    if !target.is_null() {
        ((*(*target).lpVtbl).Release)(target);
    }
    if !factory.is_null() {
        ((*(*(factory as *mut IUnknown)).lpVtbl).Release)(factory as *mut IUnknown);
    }
    return ok;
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
    let Some(image) = (unsafe { svg_pixels(factory, path, limit) }) else {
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

/// # Safety
/// The caller keeps the imaging factory and terminated path alive.
pub(crate) unsafe fn svg_pixels(
    factory: *mut IWICImagingFactory,
    path: *mut u16,
    limit: i32,
) -> Option<DecodedPicture> {
    if factory.is_null() || path.is_null() || !(1..=4096).contains(&limit) {
        return None;
    }
    let mut src = null_mut();
    if SHCreateStreamOnFileEx(path, 32, 0, 0, null_mut(), &mut src) < 0 {
        return None;
    }
    let src = Com::from_raw(src)?;
    let mut stat = zeroed::<tagSTATSTG>();
    let mut size = D2D_SIZE_F::default();
    if ((*(*src.ptr()).lpVtbl).Stat)(src.ptr(), &mut stat, STATFLAG_NONAME as u32) < 0
        || !(1..=8 * 1024 * 1024).contains(&stat.cbSize.QuadPart)
        || !svg_viewport(src.ptr(), &mut size)
    {
        return None;
    }
    let scale = (f64::from(limit) / f64::from(size.width.max(size.height))).min(1.);
    let w = (f64::from(size.width) * scale).round().max(1.) as i32;
    let h = (f64::from(size.height) * scale).round().max(1.) as i32;
    let mut image = DecodedPicture::blank(w, h)?;
    let mut bitmap = null_mut();
    if ((*(*factory).lpVtbl).CreateBitmap)(
        factory,
        w as u32,
        h as u32,
        &raw const GUID_WICPixelFormat32bppPBGRA,
        WICBitmapCacheOnLoad,
        &mut bitmap,
    ) < 0
    {
        return None;
    }
    let bitmap = Com::from_raw(bitmap)?;
    if !draw_vector(bitmap.ptr(), src.ptr(), size, w, h, 0.) {
        return None;
    }
    if ((*(*bitmap.ptr()).lpVtbl).CopyPixels)(
        bitmap.ptr(),
        null_mut(),
        (w * 4) as u32,
        (w * h * 4) as u32,
        image.pixels.as_mut_ptr().cast(),
    ) < 0
    {
        return None;
    }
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
/// The editor thread must have a live module instance for the icon resources.
pub(crate) unsafe fn render_icon_sheet(n: i32, px: i32, dark: bool) -> Option<Vec<u32>> {
    let len = icon_pixel_count(n, px)?;
    let mut pixels = Vec::<u32>::new();
    pixels.try_reserve_exact(len).ok()?;
    pixels.resize(len, 0);
    let res: *mut c_void = FindResourceW(
        app().instance.get(),
        (103u16 as u64) as *mut u16,
        (10u16 as u64) as *mut u16,
    );
    let resource: *mut c_void = if !res.is_null() {
        LoadResource(app().instance.get(), res)
    } else {
        null_mut::<c_void>()
    };
    if resource.is_null() {
        return None;
    }
    let data: *mut u8 = LockResource(resource) as *mut u8;
    let bytes: usize = SizeofResource(app().instance.get(), res) as usize;
    if data.is_null() || bytes == 0 {
        return None;
    }
    const columns: i32 = 24;
    let rows: i32 = ((n + columns) - 1) / columns;
    let w: i32 = columns * 2 * px;
    let h: i32 = rows * 2 * px;
    if bytes > MAX_ICON_BYTES {
        return None;
    }
    // SAFETY: the caller keeps this module loaded. LockResource supplies
    // at least the checked number of immutable bytes from SizeofResource.
    let mut markup = unsafe { std::slice::from_raw_parts(data, bytes) }.to_vec();
    let _apartment = ComApartment::single_threaded();
    // SAFETY: an empty shell memory stream transfers one reference, held
    // until the bitmap and Direct2D target have finished using it.
    let mut src = unsafe { Com::from_raw(SHCreateMemStream(null_mut(), 0)) }?;
    icon_markup(&mut markup, dark, |bytes| write_icon(&mut src, bytes))?;
    rewind(&mut src)?;
    let factory = unsafe { imaging_factory() }?;
    let mut bitmap = null_mut::<IWICBitmap>();
    let size: D2D_SIZE_F = D2D_SIZE_F {
        width: (columns as f32) * 40.0f32,
        height: (rows as f32) * 40.0f32,
    };
    let factory_ptr = factory.ptr();
    // SAFETY: validated icon dimensions and a separate bitmap output slot.
    if unsafe {
        ((*(*factory_ptr).lpVtbl).CreateBitmap)(
            factory_ptr,
            w as u32,
            h as u32,
            &raw const GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
            &mut bitmap,
        )
    } < 0
    {
        return None;
    }
    let target = unsafe { Com::from_raw(bitmap) }?;
    if !unsafe {
        draw_vector(
            target.ptr(),
            src.ptr(),
            size,
            w,
            h,
            if px & 1 != 0 { -0.5 } else { 0. },
        )
    } {
        return None;
    }
    for (i, icon) in pixels.chunks_exact_mut((px * px) as usize).enumerate() {
        let i = i as i32;
        let mut region = WICRect {
            X: (i % columns) * 2 * px + px / 2,
            Y: (i / columns) * 2 * px + px / 2,
            Width: px,
            Height: px,
        };
        // WIC writes one checked rectangle into its own contiguous tile.
        if ((*(*bitmap).lpVtbl).CopyPixels)(
            bitmap,
            &mut region,
            (px * 4) as u32,
            std::mem::size_of_val(icon) as u32,
            icon.as_mut_ptr().cast(),
        ) < 0
        {
            return None;
        }
    }
    Some(pixels)
}
