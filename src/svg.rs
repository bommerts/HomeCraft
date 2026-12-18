use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgFactoryOps {
    pub reserved: [*mut c_void; 13],
    pub create_wic: *mut c_void,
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
    pub transform: *mut c_void,
    pub reserved2: [*mut c_void; 16],
    pub clear: *mut c_void,
    pub begin: *mut c_void,
    pub end: *mut c_void,
    pub reserved3: [*mut c_void; 65],
    pub create_svg: *mut c_void,
    pub draw_svg: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SvgTarget {
    pub methods: *mut SvgTargetOps,
}
static mut iid_factory: _GUID = unsafe {
    _GUID {
        Data1: 102048327u32,
        Data2: 28496u16,
        Data3: 18010u16,
        Data4: [146u8, 69u8, 17u8, 139u8, 253u8, 59u8, 96u8, 7u8],
    }
};
static mut iid_context: _GUID = unsafe {
    _GUID {
        Data1: 2016858696u32,
        Data2: 26828u16,
        Data3: 19958u16,
        Data4: [185u8, 232u8, 222u8, 153u8, 27u8, 246u8, 46u8, 183u8],
    }
};
static mut iid_reader: _GUID = unsafe {
    _GUID {
        Data1: 1920597121u32,
        Data2: 28829u16,
        Data3: 16533u16,
        Data4: [182u8, 61u8, 105u8, 254u8, 75u8, 13u8, 144u8, 48u8],
    }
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
                (*(&raw mut values as *mut f64).offset(i as isize)) = wcstod(s, &raw mut end);
                if (end == s
                    || !(fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        *(&raw mut values as *mut f64).offset(i as isize) as f64,
                    ) <= 0)
                    || fabs(*(&raw mut values as *mut f64).offset(i as isize)) > 1000000000.0f64)
                {
                    return v(0.0f64, 0.0f64);
                }
                s = end;
            }
            i += 1;
        }
    }
    return if (*(&raw mut values as *mut f64).offset(2isize)) > 0.0f64
        && (*(&raw mut values as *mut f64).offset(3isize)) > 0.0f64
    {
        v(
            *(&raw mut values as *mut f64).offset(2isize),
            *(&raw mut values as *mut f64).offset(3isize),
        )
    } else {
        v(0.0f64, 0.0f64)
    };
}

/* Read the outer drawing size before allocating any bitmap. Do not
resolve external files, process DTDs, or load active content. */

unsafe fn svg_viewport(src: *mut IStream, size: *mut D2D_SIZE_F) -> bool {
    let mut reader: *mut IXmlReader = null_mut::<IXmlReader>();
    if (CreateXmlReader(
        &raw mut iid_reader,
        &raw mut reader as *mut *mut c_void,
        null_mut::<IMalloc>(),
    ) < 0)
    {
        return false;
    }
    let mut valid: bool = (transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut IXmlReader, u32, i64) -> i32,
    >((*(*reader).lpVtbl).SetProperty)(
        reader,
        XmlReaderProperty_DtdProcessing as u32,
        DtdProcessing_Prohibit as i64,
    ) >= 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader, u32, i64) -> i32>(
            (*(*reader).lpVtbl).SetProperty,
        )(reader, XmlReaderProperty_MaxElementDepth as u32, 64i64)
            >= 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader, u32, i64) -> i32>(
            (*(*reader).lpVtbl).SetProperty,
        )(reader, XmlReaderProperty_XmlResolver as u32, 0i64)
            >= 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader, *mut IUnknown) -> i32>(
            (*(*reader).lpVtbl).SetInput,
        )(reader, src as *mut IUnknown)
            >= 0);
    let mut type_: i32 = 0;
    let mut hr: i32 = 0;
    let mut w: f64 = 0.0f64;
    let mut h: f64 = 0.0f64;
    let mut box_: V = zeroed::<V>();
    let mut elements: i32 = 0;
    let mut attrs: i32 = 0;
    'cycle1: while ((valid as i32) != 0
        && {
            let value = transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IXmlReader, *mut i32) -> i32,
            >((*(*reader).lpVtbl).Read)(reader, &raw mut type_);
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
            let place = &raw mut elements;
            *place += 1;
            *place
        } > 50000
            || transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IXmlReader, *mut *mut u16, *mut u32) -> i32,
            >((*(*reader).lpVtbl).GetLocalName)(
                reader, &raw mut name, null_mut::<u32>()
            ) < 0
            || (elements == 1 && wcscmp(name, wide_ptr!("svg")) != 0)
            || _wcsicmp(name, wide_ptr!("script")) == 0
            || _wcsicmp(name, wide_ptr!("foreignObject")) == 0
        {
            valid = false;
            break 'cycle1;
        }
        hr = transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader) -> i32>(
            (*(*reader).lpVtbl).MoveToFirstAttribute,
        )(reader);
        'cycle2: while hr == 0 {
            if {
                let place = &raw mut attrs;
                *place += 1;
                *place
            } > 300000
                || transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut IXmlReader, *mut *mut u16, *mut u32) -> i32,
                >((*(*reader).lpVtbl).GetLocalName)(
                    reader, &raw mut name, null_mut::<u32>()
                ) < 0
                || transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut IXmlReader, *mut *mut u16, *mut u32) -> i32,
                >((*(*reader).lpVtbl).GetValue)(
                    reader, &raw mut value, null_mut::<u32>()
                ) < 0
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
            hr = transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader) -> i32>(
                (*(*reader).lpVtbl).MoveToNextAttribute,
            )(reader);
        }
        if hr < 0
            || transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader) -> i32>(
                (*(*reader).lpVtbl).MoveToElement,
            )(reader)
                < 0
        {
            valid = false;
        }
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut IXmlReader) -> u32>(
        (*(*reader).lpVtbl).Release,
    )(reader);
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
    return (transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut IStream, _LARGE_INTEGER, u32, *mut _ULARGE_INTEGER) -> i32,
    >((*(*src).lpVtbl).Seek)(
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
    let mut p: D2D1_RENDER_TARGET_PROPERTIES = zeroed::<D2D1_RENDER_TARGET_PROPERTIES>();
    p.pixelFormat.format = DXGI_FORMAT_B8G8R8A8_UNORM;
    p.pixelFormat.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
    p.dpiX = {
        let value = 96.0f32;
        p.dpiY = value;
        value
    };
    let mut ok: bool = (D2D1CreateFactory(
        D2D1_FACTORY_TYPE_SINGLE_THREADED,
        &raw mut iid_factory,
        null_mut::<D2D1_FACTORY_OPTIONS>(),
        &raw mut factory as *mut *mut c_void,
    ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut SvgFactory,
                *mut IWICBitmap,
                *mut D2D1_RENDER_TARGET_PROPERTIES,
                *mut *mut IUnknown,
            ) -> i32,
        >((*(*factory).methods).create_wic)(
            factory, bitmap, &raw mut p, &raw mut target
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IUnknown, *mut _GUID, *mut *mut c_void) -> i32,
        >((*(*target).lpVtbl).QueryInterface)(
            target,
            &raw mut iid_context,
            &raw mut t as *mut *mut c_void,
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut SvgTarget,
                *mut IStream,
                D2D_SIZE_F,
                *mut *mut IUnknown,
            ) -> i32,
        >((*(*t).methods).create_svg)(t, src, size, &raw mut doc)
            >= 0);
    if ok {
        let mut transform: D2D_MATRIX_3X2_F = zeroed::<D2D_MATRIX_3X2_F>();
        transform.anon.second._11 = (w as f32) / size.width;
        transform.anon.second._22 = (h as f32) / size.height;
        transform.anon.second._31 = {
            let value = shift;
            transform.anon.second._32 = value;
            value
        };
        transmute::<*mut c_void, unsafe extern "C" fn(*mut SvgTarget)>((*(*t).methods).begin)(t);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut SvgTarget, *mut _D3DCOLORVALUE)>(
            (*(*t).methods).clear,
        )(t, null_mut::<_D3DCOLORVALUE>());
        transmute::<*mut c_void, unsafe extern "C" fn(*mut SvgTarget, *mut D2D_MATRIX_3X2_F)>(
            (*(*t).methods).transform,
        )(t, &raw mut transform);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut SvgTarget, *mut IUnknown)>(
            (*(*t).methods).draw_svg,
        )(t, doc);
        ok = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut SvgTarget, *mut u64, *mut u64) -> i32,
        >((*(*t).methods).end)(t, null_mut::<u64>(), null_mut::<u64>())
            >= 0;
    }
    if !doc.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IUnknown) -> u32>(
            (*(*doc).lpVtbl).Release,
        )(doc);
    }
    if !t.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IUnknown) -> u32>(
            (*(*(t as *mut IUnknown)).lpVtbl).Release,
        )(t as *mut IUnknown);
    }
    if !target.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IUnknown) -> u32>(
            (*(*target).lpVtbl).Release,
        )(target);
    }
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IUnknown) -> u32>(
            (*(*(factory as *mut IUnknown)).lpVtbl).Release,
        )(factory as *mut IUnknown);
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn svg_picture(
    factory: *mut IWICImagingFactory,
    path: *mut u16,
    limit: i32,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    if factory.is_null() || limit < 1 || limit > 4096 {
        return false;
    }
    let mut src: *mut IStream = null_mut::<IStream>();
    if (SHCreateStreamOnFileEx(
        path,
        (0 | 32) as u32,
        0u32,
        0,
        null_mut::<IStream>(),
        &raw mut src,
    ) < 0)
    {
        return false;
    }
    let mut stat: tagSTATSTG = zeroed::<tagSTATSTG>();
    let mut size: D2D_SIZE_F = zeroed::<D2D_SIZE_F>();
    let mut ok: bool = (transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut IStream, *mut tagSTATSTG, u32) -> i32,
    >((*(*src).lpVtbl).Stat)(src, &raw mut stat, STATFLAG_NONAME as u32)
        >= 0
        && stat.cbSize.QuadPart > 0u64
        && stat.cbSize.QuadPart <= ((8u32 * 1024u32 * 1024u32) as u64)
        && (svg_viewport(src, &raw mut size) as i32) != 0);
    let mut bitmap: *mut IWICBitmap = null_mut::<IWICBitmap>();
    if ok {
        let scale: f64 = fmin(
            1.0f64,
            (limit as f64) / fmax(size.width as f64, size.height as f64),
        );
        let w: i32 = fmax(1.0f64, round((size.width as f64) * scale)) as i32;
        let h: i32 = fmax(1.0f64, round((size.height as f64) * scale)) as i32;
        ok = (transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICImagingFactory,
                u32,
                u32,
                *mut _GUID,
                i32,
                *mut *mut IWICBitmap,
            ) -> i32,
        >((*(*factory).lpVtbl).CreateBitmap)(
            factory,
            w as u32,
            h as u32,
            &raw mut GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
            &raw mut bitmap,
        ) >= 0
            && (draw_vector(bitmap, src, size, w, h, 0.0f32) as i32) != 0);
        if ok {
            let data: *mut u32 =
                (resize(null_mut::<c_void>(), (w as usize) * (h as usize) * 4usize) as *mut u32);
            ok = (transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IWICBitmap, *mut WICRect, u32, u32, *mut u8) -> i32,
            >((*(*bitmap).lpVtbl).CopyPixels)(
                bitmap,
                null_mut::<WICRect>(),
                (4 * w) as u32,
                (4 * w * h) as u32,
                data as *mut u8,
            ) >= 0);
            if ok {
                {
                    let mut i: i32 = 0;
                    while i < w * h {
                        {
                            let p: *mut u8 = data.offset(i as isize) as *mut u8;
                            let a: i32 = *p.offset(3isize) as i32;
                            if a != 0 && a < 255 {
                                {
                                    let mut k: i32 = 0;
                                    while k < 3 {
                                        (*p.offset(k as isize)) = fmin(
                                            255.0f64,
                                            (((*p.offset(k as isize) as i32) * 255 + a / 2) / a)
                                                as f64,
                                        )
                                            as u8;
                                        k += 1;
                                    }
                                }
                            }
                        }
                        i += 1;
                    }
                }
                (*pixels) = data;
                (*width) = w;
                (*height) = h;
            } else {
                free(data as *mut c_void);
            }
        }
    }
    if !bitmap.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmap) -> u32>(
            (*(*bitmap).lpVtbl).Release,
        )(bitmap);
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>((*(*src).lpVtbl).Release)(
        src,
    );
    return ok;
}

/* Direct2D's SVG subset omits text. Convert the short labels in our
embedded icon sheet to outlines with the local Windows fonts. This
parser accepts only our resource format, never an imported drawing. */

unsafe fn icon_write(out: *mut IStream, data: *mut i8, n: usize) -> bool {
    let mut written: u32 = 0;
    return (n <= ((1024 * 1024) as usize)
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IStream, *mut c_void, u32, *mut u32) -> i32,
        >((*(*out).lpVtbl).Write)(out, data as *mut c_void, n as u32, &raw mut written)
            >= 0
        && (written as usize) == n);
}

unsafe fn icon_caption(dc: *mut c_void, out: *mut IStream, tag: *mut i8) -> bool {
    let mut face: [i8; 32] = [0; 32];
    let mut color0: [i8; 8] = [0; 8];
    let mut text0: [i8; 32] = [0; 32];
    let mut weight: i32 = 0;
    let mut x: f64 = 0.0;
    let mut y: f64 = 0.0;
    let mut size: f64 = 0.0;
    if (      sscanf(tag, c"<text x=\"%lf\" y=\"%lf\" font-family=\"%31[^\"]\" font-size=\"%lf\" font-weight=\"%d\" text-anchor=\"middle\" fill=\"%7[^\"]\" stroke=\"none\">%31[^<]".as_ptr().cast_mut(),  &raw mut x ,  &raw mut y ,   &raw mut face  as *mut i8 ,  &raw mut size ,  &raw mut weight ,   &raw mut color0  as *mut i8 ,   &raw mut text0  as *mut i8 ) != 7  || !(fpclassify(2, 1,  -1i32 ,  -2i32 , 0, ( x + y  + size) as f64) <= 0)  ||  fabs(x) > 100.0f64   ||  fabs(y) > 100.0f64   ||  size <= 0.0f64   ||  size > 100.0f64   ||  ( *(( &raw mut color0  as *mut i8)).offset(0isize)  as i32) != 35 ) {
return false;
}
    let mut family: [u16; 32] = [0; 32];
    let mut label: [u16; 32] = [0; 32];
    wide(
        &raw mut family as *mut u16,
        ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
        &raw mut face as *mut i8,
    );
    wide(
        &raw mut label as *mut u16,
        ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
        &raw mut text0 as *mut i8,
    );
    let font: *mut c_void = CreateFontW(
        -1024i32,
        0,
        0,
        0,
        weight,
        0u32,
        0u32,
        0u32,
        1u32,
        7u32,
        0u32,
        4u32,
        0u32,
        &raw mut family as *mut u16,
    );
    if font.is_null() {
        return false;
    }
    let old: *mut c_void = SelectObject(dc, font);
    let mut ok: bool = !old.is_null()
        && BeginPath(dc) != 0
        && TextOutW(
            dc,
            0,
            0,
            &raw mut label as *mut u16,
            wcslen(&raw mut label as *mut u16) as i32,
        ) != 0
        && EndPath(dc) != 0;
    let count0: i32 = (if (ok as i32) != 0 {
        GetPath(dc, null_mut::<tagPOINT>(), null_mut::<u8>(), 0)
    } else {
        0
    });
    ok = count0 > 0 && count0 <= 4096;
    if ok {
        let points: *mut tagPOINT =
            (malloc(((count0 as usize) * size_of::<tagPOINT>())) as *mut tagPOINT);
        let types: *mut u8 = malloc(count0 as usize) as *mut u8;
        let cap: usize = (count0 as usize) * 32usize + 256usize;
        let path: *mut i8 = malloc(cap) as *mut i8;
        ok = !points.is_null()
            && !types.is_null()
            && !path.is_null()
            && GetPath(dc, points, types, count0) == count0;
        if ok {
            let header: i32 = snprintf(path,  256usize , c"<path fill=\"%s\" stroke=\"none\" transform=\"translate(%.5f %.5f) scale(%.9f)\" d=\"".as_ptr().cast_mut(),   &raw mut color0  as *mut i8 , x, y,  size / 1024.0f64 );
            ok = header > 0 && header < 256;
            let mut n: usize = header as usize;
            let mut curve: i32 = 0;
            {
                let mut i: i32 = 0;
                'cycle1: while ((ok as i32) != 0 && i < count0) {
                    {
                        let type_: i32 = (*types.offset(i as isize) as i32) & (!1);
                        let cmd: i8 = (if type_ == 6 {
                            77
                        } else {
                            (if type_ == 2 {
                                76
                            } else {
                                (if curve != 0 { 32 } else { 67 })
                            })
                        }) as i8;
                        curve = if type_ == 4 { ((curve + 1) % 3) } else { 0 };
                        let added: i32 = snprintf(
                            path.offset(n as isize),
                            cap - n,
                            c"%c%ld %ld".as_ptr().cast_mut(),
                            cmd as i32,
                            (*points.offset(i as isize)).x,
                            (*points.offset(i as isize)).y,
                        );
                        if added < 0 || added >= 30 {
                            ok = false;
                            break 'cycle1;
                        }
                        n += added as usize;
                        if ((*types.offset(i as isize) as i32) & 1) != 0 {
                            (*path.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = 90 as i8;
                        }
                    }
                    i += 1;
                }
            }
            if ((ok as i32) != 0 && n <= cap - 3usize) {
                memcpy(
                    path.offset(n as isize) as *mut c_void,
                    c"\"/>".as_ptr().cast_mut() as *mut c_void,
                    3usize,
                );
                ok = icon_write(out, path, n + 3usize);
            } else {
                ok = false;
            }
        }
        free(points as *mut c_void);
        free(types as *mut c_void);
        free(path as *mut c_void);
    }
    AbortPath(dc);
    if !old.is_null() {
        SelectObject(dc, old);
    }
    DeleteObject(font);
    return ok;
}

unsafe fn dark_ink(data: *mut i8) {
    static mut palette: [[*mut i8; 2]; 8] = unsafe {
        [
            [
                c"#3a3f46".as_ptr().cast_mut(),
                c"#d9dde2".as_ptr().cast_mut(),
            ],
            [
                c"#6c737c".as_ptr().cast_mut(),
                c"#a6adb5".as_ptr().cast_mut(),
            ],
            [
                c"#ffffff".as_ptr().cast_mut(),
                c"#474b51".as_ptr().cast_mut(),
            ],
            [
                c"#dde1e6".as_ptr().cast_mut(),
                c"#5a6068".as_ptr().cast_mut(),
            ],
            [
                c"#c6e6fa".as_ptr().cast_mut(),
                c"#4f7894".as_ptr().cast_mut(),
            ],
            [
                c"#a8cdf4".as_ptr().cast_mut(),
                c"#4d7aa8".as_ptr().cast_mut(),
            ],
            [
                c"#c7c3b8".as_ptr().cast_mut(),
                c"#8d8a82".as_ptr().cast_mut(),
            ],
            [
                c"#334155".as_ptr().cast_mut(),
                c"#d9dde2".as_ptr().cast_mut(),
            ],
        ]
    };
    {
        let mut p: *mut i8 = strchr(data, 35);
        while !p.is_null() {
            {
                {
                    let mut i: i32 = 0;
                    'cycle2: while (i
                        < ((size_of::<[[*mut i8; 2]; 8]>() / size_of::<[*mut i8; 2]>()) as i32))
                    {
                        if strncmp(
                            p,
                            *((&raw mut palette as *mut [*mut i8; 2]).offset(i as isize)
                                as *mut *mut i8)
                                .offset(0isize),
                            7usize,
                        ) == 0
                            && (*p.offset(7isize) as i32) == 34
                        {
                            memcpy(
                                p as *mut c_void,
                                *((&raw mut palette as *mut [*mut i8; 2]).offset(i as isize)
                                    as *mut *mut i8)
                                    .offset(1isize) as *mut c_void,
                                7usize,
                            );
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
            }
            p = strchr(p.offset(1isize), 35);
        }
    }
}

unsafe fn icon_markup(data: *mut u8, bytes: usize, dark: bool) -> *mut IStream {
    if data.is_null() || bytes == 0 || bytes > ((1024 * 1024) as usize) {
        return null_mut::<IStream>();
    }
    let copy0: *mut i8 = malloc(bytes + 1usize) as *mut i8;
    if copy0.is_null() {
        return null_mut::<IStream>();
    }
    memcpy(copy0 as *mut c_void, data as *mut c_void, bytes);
    (*copy0.offset(bytes as isize)) = 0 as i8;
    if dark {
        dark_ink(copy0);
    }
    let mut stream: *mut IStream = SHCreateMemStream(null_mut::<u8>(), 0u32);
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    let mut ok: bool = !stream.is_null() && !dc.is_null();
    if !dc.is_null() {
        SetTextAlign(dc, (6 | 24) as u32);
        SetBkMode(dc, 1);
    }
    let mut p: *mut i8 = copy0;
    let mut tag: *mut i8 = null_mut::<i8>();
    let mut captions: i32 = 0;
    while ((ok as i32) != 0
        && !({
            let value = strstr(p, c"<text ".as_ptr().cast_mut());
            tag = value;
            value
        })
        .is_null())
    {
        let end: *mut i8 = strstr(tag, c"</text>".as_ptr().cast_mut());
        ok = (!end.is_null()
            && {
                let place = &raw mut captions;
                *place += 1;
                *place
            } <= 512
            && (icon_write(stream, p, tag.offset_from(p) as usize) as i32) != 0
            && (icon_caption(dc, stream, tag) as i32) != 0);
        if ok {
            p = end.offset(7isize);
        }
    }
    ok = ((ok as i32) != 0
        && (icon_write(stream, p, strlen(p)) as i32) != 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IStream, _LARGE_INTEGER, u32, *mut _ULARGE_INTEGER) -> i32,
        >((*(*stream).lpVtbl).Seek)(
            stream,
            zeroed::<_LARGE_INTEGER>(),
            STREAM_SEEK_SET as u32,
            null_mut::<_ULARGE_INTEGER>(),
        ) >= 0);
    if !dc.is_null() {
        DeleteDC(dc);
    }
    free(copy0 as *mut c_void);
    if !ok && !stream.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
            (*(*stream).lpVtbl).Release,
        )(stream);
        stream = null_mut::<IStream>();
    }
    return stream;
}

#[no_mangle]
pub unsafe extern "C" fn paint_icon_sheet(n: i32, px: i32, dark: bool, icons: *mut u8) -> bool {
    if icons.is_null() || n <= 0 || n > 1024 || px < 8 || px > 96 {
        return false;
    }
    let res: *mut c_void = FindResourceW(
        app.instance,
        (103u16 as u64) as *mut u16,
        (10u16 as u64) as *mut u16,
    );
    let resource: *mut c_void = if !res.is_null() {
        LoadResource(app.instance, res)
    } else {
        null_mut::<c_void>()
    };
    if resource.is_null() {
        return false;
    }
    let data: *mut u8 = LockResource(resource) as *mut u8;
    let bytes: usize = SizeofResource(app.instance, res) as usize;
    const columns: i32 = 24;
    let rows: i32 = ((n + columns) - 1) / columns;
    let w: i32 = columns * 2 * px;
    let h: i32 = rows * 2 * px;
    let hr: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let mut bitmap: *mut IWICBitmap = null_mut::<IWICBitmap>();
    let src: *mut IStream = icon_markup(data, bytes, dark);
    let size: D2D_SIZE_F = D2D_SIZE_F {
        width: (columns as f32) * 40.0f32,
        height: (rows as f32) * 40.0f32,
    };
    let mut ok: bool = (!src.is_null()
        && CoCreateInstance(
            &raw mut CLSID_WICImagingFactory2,
            null_mut::<IUnknown>(),
            CLSCTX_INPROC_SERVER as u32,
            &raw mut IID_IWICImagingFactory,
            &raw mut factory as *mut *mut c_void,
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICImagingFactory,
                u32,
                u32,
                *mut _GUID,
                i32,
                *mut *mut IWICBitmap,
            ) -> i32,
        >((*(*factory).lpVtbl).CreateBitmap)(
            factory,
            w as u32,
            h as u32,
            &raw mut GUID_WICPixelFormat32bppPBGRA,
            WICBitmapCacheOnLoad,
            &raw mut bitmap,
        ) >= 0
        && (draw_vector(
            bitmap,
            src,
            size,
            w,
            h,
            if (px & 1) != 0 { (-0.5f32) } else { 0.0f32 },
        ) as i32)
            != 0);
    let stride: i32 = px * px * 4;
    {
        let mut i: i32 = 0;
        while ((ok as i32) != 0 && i < n) {
            {
                let mut box_: WICRect = WICRect {
                    X: (i % columns) * 2 * px + px / 2,
                    Y: (i / columns) * 2 * px + px / 2,
                    Width: px,
                    Height: px,
                };
                ok = (transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut IWICBitmap, *mut WICRect, u32, u32, *mut u8) -> i32,
                >((*(*bitmap).lpVtbl).CopyPixels)(
                    bitmap,
                    &raw mut box_,
                    (px * 4) as u32,
                    stride as u32,
                    icons.offset(((stride as usize) * (i as usize)) as isize),
                ) >= 0);
            }
            i += 1;
        }
    }
    if !bitmap.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmap) -> u32>(
            (*(*bitmap).lpVtbl).Release,
        )(bitmap);
    }
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if !src.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
            (*(*src).lpVtbl).Release,
        )(src);
    }
    if hr >= 0 {
        CoUninitialize();
    }
    return ok;
}
