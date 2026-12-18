use crate::*;
#[no_mangle]
pub unsafe extern "C" fn picture_filter() -> *mut u16 {
    return wide_ptr!("Images (*.png, *.jpg, *.gif, *.bmp, *.tif, *.webp, *.svg)\0*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff;*.webp;*.svg\0All files\0*.*\0");
}

unsafe fn image_quality(bag: *mut IPropertyBag2, quality: f64) -> bool {
    if bag.is_null() {
        return false;
    }
    let mut key: tagPROPBAG2 = tagPROPBAG2 {
        pstrName: wide_ptr!("ImageQuality"),
        ..zeroed()
    };
    let mut value: tagVARIANT = zeroed::<tagVARIANT>();
    (*(&raw mut value)).anon.anon.vt = VT_R4 as u16;
    (*(&raw mut value)).anon.anon.anon.fltVal = (quality * 0.01f64) as f32;
    return transmute::<
        *mut c_void,
        unsafe extern "C" fn(*mut IPropertyBag2, u32, *mut tagPROPBAG2, *mut tagVARIANT) -> i32,
    >((*(*bag).lpVtbl).Write)(bag, 1u32, &raw mut key, &raw mut value)
        >= 0;
}

/* Plans may be 16000 pixels on a side. Feed the Windows encoder bounded
strips, so it never needs a second bitmap the size of the drawing. */

unsafe fn encode_wic(
    factory: *mut IWICImagingFactory,
    stream: *mut IStream,
    pixels: *mut u8,
    w: i32,
    h: i32,
    alpha: bool,
    options: *mut Json,
    read_rows: *mut c_void,
    source: *mut c_void,
) -> bool {
    let jpeg: bool = is(
        options,
        c"format".as_ptr().cast_mut(),
        c"jpg".as_ptr().cast_mut(),
    );
    let mut bag: *mut IPropertyBag2 = null_mut::<IPropertyBag2>();
    let dpi: f64 = if (is(
        options,
        c"size".as_ptr().cast_mut(),
        c"inches".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        clamp(
            number(options, c"dpi".as_ptr().cast_mut(), 300.0f64),
            36.0f64,
            1200.0f64,
        )
    } else {
        96.0f64
    };
    let mut encoder: *mut IWICBitmapEncoder = null_mut::<IWICBitmapEncoder>();
    let mut frame0: *mut IWICBitmapFrameEncode = null_mut::<IWICBitmapFrameEncode>();
    let requested: *mut _GUID = if (alpha as i32) != 0 {
        (&raw mut GUID_WICPixelFormat32bppBGRA)
    } else {
        (&raw mut GUID_WICPixelFormat24bppBGR)
    };
    let mut fmt: _GUID = *requested;
    let mut ok: bool = (transmute::<
        *mut c_void,
        unsafe extern "C" fn(
            *mut IWICImagingFactory,
            *mut _GUID,
            *mut _GUID,
            *mut *mut IWICBitmapEncoder,
        ) -> i32,
    >((*(*factory).lpVtbl).CreateEncoder)(
        factory,
        if (jpeg as i32) != 0 {
            (&raw mut GUID_ContainerFormatJpeg)
        } else {
            (&raw mut GUID_ContainerFormatPng)
        },
        null_mut::<_GUID>(),
        &raw mut encoder,
    ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapEncoder, *mut IStream, i32) -> i32,
        >((*(*encoder).lpVtbl).Initialize)(encoder, stream, WICBitmapEncoderNoCache)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICBitmapEncoder,
                *mut *mut IWICBitmapFrameEncode,
                *mut *mut IPropertyBag2,
            ) -> i32,
        >((*(*encoder).lpVtbl).CreateNewFrame)(
            encoder,
            &raw mut frame0,
            (if (jpeg as i32) != 0 {
                (&raw mut bag)
            } else {
                null_mut::<*mut IPropertyBag2>()
            }),
        ) >= 0
        && (!jpeg
            || (image_quality(
                bag,
                clamp(
                    number(options, c"quality".as_ptr().cast_mut(), 92.0f64),
                    10.0f64,
                    100.0f64,
                ),
            ) as i32)
                != 0)
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapFrameEncode, *mut IPropertyBag2) -> i32,
        >((*(*frame0).lpVtbl).Initialize)(frame0, bag)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapFrameEncode, u32, u32) -> i32,
        >((*(*frame0).lpVtbl).SetSize)(frame0, w as u32, h as u32)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapFrameEncode, f64, f64) -> i32,
        >((*(*frame0).lpVtbl).SetResolution)(frame0, dpi, dpi)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapFrameEncode, *mut _GUID) -> i32,
        >((*(*frame0).lpVtbl).SetPixelFormat)(frame0, &raw mut fmt)
            >= 0
        && memcmp(
            requested as *mut c_void,
            &raw mut fmt as *mut c_void,
            size_of::<_GUID>(),
        ) == 0);
    let lines: i32 = image_strip(w, h);
    let packed: *mut u8 = ((if !alpha && (ok as i32) != 0 {
        malloc((w as usize) * (lines as usize) * 3usize)
    } else {
        null_mut::<c_void>()
    }) as *mut u8);
    if !alpha && packed.is_null() {
        ok = false;
    }
    {
        let mut y: i32 = 0;
        'cycle1: while (y < h && (ok as i32) != 0) {
            {
                let rows: i32 = if h - y < lines { (h - y) } else { lines };
                if alpha {
                    ok = (transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(
                            *mut IWICBitmapFrameEncode,
                            u32,
                            u32,
                            u32,
                            *mut u8,
                        ) -> i32,
                    >((*(*frame0).lpVtbl).WritePixels)(
                        frame0,
                        rows as u32,
                        (4 * w) as u32,
                        (4 * w * rows) as u32,
                        pixels.offset(((y as usize) * (w as usize) * 4usize) as isize),
                    ) >= 0);
                } else {
                    let src: *mut u8 = (if !read_rows.is_null() {
                        transmute::<
                            *mut c_void,
                            unsafe extern "C" fn(*mut c_void, i32, i32) -> *mut u8,
                        >(read_rows)(source, y, rows)
                    } else {
                        pixels.offset(((y as usize) * (w as usize) * 4usize) as isize)
                    });
                    if src.is_null() {
                        ok = false;
                        break 'cycle1;
                    }
                    {
                        let mut i: i32 = 0;
                        while i < w * rows {
                            memcpy(
                                packed.offset((i * 3) as isize) as *mut c_void,
                                src.offset((i * 4) as isize) as *mut c_void,
                                3usize,
                            );
                            i += 1;
                        }
                    }
                    ok = (transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(
                            *mut IWICBitmapFrameEncode,
                            u32,
                            u32,
                            u32,
                            *mut u8,
                        ) -> i32,
                    >((*(*frame0).lpVtbl).WritePixels)(
                        frame0,
                        rows as u32,
                        (3 * w) as u32,
                        (3 * w * rows) as u32,
                        packed,
                    ) >= 0);
                }
            }
            y += lines;
        }
    }
    free(packed as *mut c_void);
    ok = ((ok as i32) != 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapFrameEncode) -> i32>(
            (*(*frame0).lpVtbl).Commit,
        )(frame0)
            >= 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapEncoder) -> i32>(
            (*(*encoder).lpVtbl).Commit,
        )(encoder)
            >= 0);
    if !bag.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IPropertyBag2) -> u32>(
            (*(*bag).lpVtbl).Release,
        )(bag);
    }
    if !frame0.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapFrameEncode) -> u32>(
            (*(*frame0).lpVtbl).Release,
        )(frame0);
    }
    if !encoder.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapEncoder) -> u32>(
            (*(*encoder).lpVtbl).Release,
        )(encoder);
    }
    return ok;
}

unsafe fn image_stream(
    factory: *mut IWICImagingFactory,
    pixels: *mut u8,
    w: u32,
    h: u32,
    alpha: bool,
    options: *mut Json,
) -> *mut IStream {
    let mut stream: *mut IStream = null_mut::<IStream>();
    if pixels.is_null()
        || w == 0
        || h == 0
        || w > 16384u32
        || h > 16384u32
        || CreateStreamOnHGlobal(null_mut::<c_void>(), 1, &raw mut stream) < 0
    {
        return null_mut::<IStream>();
    }
    if !encode_wic(
        factory,
        stream,
        pixels,
        w as i32,
        h as i32,
        alpha,
        options,
        null_mut::<c_void>(),
        null_mut::<c_void>(),
    ) {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
            (*(*stream).lpVtbl).Release,
        )(stream);
        return null_mut::<IStream>();
    }
    return stream;
}

#[no_mangle]
pub unsafe extern "C" fn save_image_rows(
    path: *mut u16,
    w: i32,
    h: i32,
    options: *mut Json,
    read_rows: *mut c_void,
    source: *mut c_void,
    cancel: *mut i32,
) -> bool {
    if read_rows.is_null() || w < 1 || h < 1 || w > 16384 || h > 16384 {
        return false;
    }
    if is(
        options,
        c"format".as_ptr().cast_mut(),
        c"webp".as_ptr().cast_mut(),
    ) {
        let mut output: FileOutput = zeroed::<FileOutput>();
        let f: *mut c_void = begin_output(&raw mut output, path);
        let quality: i32 = clamp(
            number(options, c"quality".as_ptr().cast_mut(), 92.0f64),
            10.0f64,
            100.0f64,
        ) as i32;
        return !f.is_null()
            && (end_output(
                &raw mut output,
                (webp_rows(f, w, h, quality, read_rows, source) as i32) != 0
                    && (cancel.is_null() || load_shared(cancel) == 0),
            ) as i32)
                != 0;
    }
    if (*text(options, c"format".as_ptr().cast_mut()) as i32) != 0
        && !is(
            options,
            c"format".as_ptr().cast_mut(),
            c"png".as_ptr().cast_mut(),
        )
        && !is(
            options,
            c"format".as_ptr().cast_mut(),
            c"jpg".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    let temp: *mut u16 = file_buffer();
    if !saving_name(path, temp) {
        free(temp as *mut c_void);
        return false;
    }
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let mut out: *mut IStream = null_mut::<IStream>();
    let mut ok: bool = (CoCreateInstance(
        &raw mut CLSID_WICImagingFactory2,
        null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut IID_IWICImagingFactory,
        &raw mut factory as *mut *mut c_void,
    ) >= 0
        && SHCreateStreamOnFileEx(
            temp,
            ((1 | 16) | 0) as u32,
            128u32,
            1,
            null_mut::<IStream>(),
            &raw mut out,
        ) >= 0);
    if !out.is_null() {
        ok = ((ok as i32) != 0
            && (encode_wic(
                factory,
                out,
                null_mut::<u8>(),
                w,
                h,
                false,
                options,
                read_rows,
                source,
            ) as i32)
                != 0
            && transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream, u32) -> i32>(
                (*(*out).lpVtbl).Commit,
            )(out, STGC_DEFAULT as u32)
                >= 0);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
            (*(*out).lpVtbl).Release,
        )(out);
        ok = (ok as i32) != 0
            && (cancel.is_null() || load_shared(cancel) == 0)
            && MoveFileExW(temp, path, (1 | 8) as u32) != 0;
        if !ok {
            DeleteFileW(temp);
        }
    }
    free(temp as *mut c_void);
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn bitmap_png(
    factory: *mut IWICImagingFactory,
    pixels: *mut u8,
    w: u32,
    h: u32,
    alpha: bool,
) -> *mut IStream {
    return image_stream(factory, pixels, w, h, alpha, null_mut::<Json>());
}

unsafe fn read_bitmap(
    factory: *mut IWICImagingFactory,
    decoder: *mut IWICBitmapDecoder,
    limit: i32,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    let mut frame0: *mut IWICBitmapFrameDecode = null_mut::<IWICBitmapFrameDecode>();
    let mut converter: *mut IWICFormatConverter = null_mut::<IWICFormatConverter>();
    let mut scale: *mut IWICBitmapScaler = null_mut::<IWICBitmapScaler>();
    let mut w: u32 = 0u32;
    let mut h: u32 = 0u32;
    (*pixels) = null_mut::<u32>();
    (*width) = {
        let value = 0;
        (*height) = value;
        value
    };
    let mut ok: bool = (limit > 0
        && limit <= 4096
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICBitmapDecoder,
                u32,
                *mut *mut IWICBitmapFrameDecode,
            ) -> i32,
        >((*(*decoder).lpVtbl).GetFrame)(decoder, 0u32, &raw mut frame0)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICBitmapFrameDecode, *mut u32, *mut u32) -> i32,
        >((*(*frame0).lpVtbl).GetSize)(frame0, &raw mut w, &raw mut h)
            >= 0
        && w > 0u32
        && h > 0u32
        && w <= 32768u32
        && h <= 32768u32
        && (w as u64) * (h as u64) <= 100000000u64);
    let mut src: *mut IWICBitmapSource = frame0 as *mut IWICBitmapSource;
    if (ok as i32) != 0 && (w > (limit as u32) || h > (limit as u32)) {
        let ratio: f64 = (limit as f64) / fmax(w as f64, h as f64);
        w = fmax(1.0f64, round((w as f64) * ratio)) as u32;
        h = fmax(1.0f64, round((h as f64) * ratio)) as u32;
        ok = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICImagingFactory, *mut *mut IWICBitmapScaler) -> i32,
        >((*(*factory).lpVtbl).CreateBitmapScaler)(factory, &raw mut scale)
            >= 0
            && transmute::<
                *mut c_void,
                unsafe extern "C" fn(
                    *mut IWICBitmapScaler,
                    *mut IWICBitmapSource,
                    u32,
                    u32,
                    i32,
                ) -> i32,
            >((*(*scale).lpVtbl).Initialize)(
                scale, src, w, h, WICBitmapInterpolationModeFant
            ) >= 0;
        src = scale as *mut IWICBitmapSource;
    }
    if ok {
        ok = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICImagingFactory, *mut *mut IWICFormatConverter) -> i32,
        >((*(*factory).lpVtbl).CreateFormatConverter)(factory, &raw mut converter)
            >= 0
            && transmute::<
                *mut c_void,
                unsafe extern "C" fn(
                    *mut IWICFormatConverter,
                    *mut IWICBitmapSource,
                    *mut _GUID,
                    i32,
                    *mut IWICPalette,
                    f64,
                    i32,
                ) -> i32,
            >((*(*converter).lpVtbl).Initialize)(
                converter,
                src,
                &raw mut GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                null_mut::<IWICPalette>(),
                0.0f64,
                WICBitmapPaletteTypeCustom,
            ) >= 0;
    }
    if ok {
        let stride: u32 = w * 4u32;
        let data: *mut u32 =
            (resize(null_mut::<c_void>(), (stride as usize) * (h as usize)) as *mut u32);
        ok = (transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICFormatConverter, *mut WICRect, u32, u32, *mut u8) -> i32,
        >((*(*converter).lpVtbl).CopyPixels)(
            converter,
            null_mut::<WICRect>(),
            stride,
            stride * h,
            data as *mut u8,
        ) >= 0);
        if ok {
            (*width) = w as i32;
            (*height) = h as i32;
            (*pixels) = data;
        } else {
            free(data as *mut c_void);
        }
    }
    if !converter.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICFormatConverter) -> u32>(
            (*(*converter).lpVtbl).Release,
        )(converter);
    }
    if !scale.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapScaler) -> u32>(
            (*(*scale).lpVtbl).Release,
        )(scale);
    }
    if !frame0.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapFrameDecode) -> u32>(
            (*(*frame0).lpVtbl).Release,
        )(frame0);
    }
    return ok;
}

unsafe fn embed_bytes(picture: *mut Json, data: *mut u8, bytes: u32, prefix: *mut i8) -> bool {
    if picture.is_null() || data.is_null() || bytes == 0 || bytes > 12u32 * 1024u32 * 1024u32 {
        return false;
    }
    let mut cap: u32 = 0u32;
    let flags: u32 = (1 | 1073741824) as u32;
    if CryptBinaryToStringA(data, bytes, flags, null_mut::<i8>(), &raw mut cap) == 0 {
        return false;
    }
    let n: usize = strlen(prefix);
    let url: *mut i8 = (resize(null_mut::<c_void>(), n + (cap as usize)) as *mut i8);
    memcpy(url as *mut c_void, prefix as *mut c_void, n);
    let ok: bool =
        CryptBinaryToStringA(data, bytes, flags, url.offset(n as isize), &raw mut cap) != 0;
    if ok {
        setstr(picture, c"dataUrl".as_ptr().cast_mut(), url);
    }
    free(url as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn set_picture_bytes(
    picture: *mut Json,
    data: *mut u8,
    bytes: u32,
    jpeg: bool,
) -> bool {
    return (bytes <= 8u32 * 1024u32 * 1024u32
        && (embed_bytes(
            picture,
            data,
            bytes,
            if (jpeg as i32) != 0 {
                c"data:image/jpeg;base64,".as_ptr().cast_mut()
            } else {
                c"data:image/png;base64,".as_ptr().cast_mut()
            },
        ) as i32)
            != 0);
}

unsafe fn embed_picture(picture: *mut Json, stream: *mut IStream, jpeg: bool) -> bool {
    if stream.is_null() {
        return false;
    }
    let mut mem: *mut c_void = null_mut::<c_void>();
    let mut stat: tagSTATSTG = zeroed::<tagSTATSTG>();
    let mut ok: bool =
        (transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream, *mut tagSTATSTG, u32) -> i32>(
            (*(*stream).lpVtbl).Stat,
        )(stream, &raw mut stat, STATFLAG_NONAME as u32)
            >= 0
            && stat.cbSize.QuadPart > 0u64
            && stat.cbSize.QuadPart <= ((6 * 1024 * 1024) as u64)
            && GetHGlobalFromStream(stream, &raw mut mem) >= 0);
    let data: *mut u8 = ((if (ok as i32) != 0 {
        GlobalLock(mem)
    } else {
        null_mut::<c_void>()
    }) as *mut u8);
    if !data.is_null() {
        ok = set_picture_bytes(picture, data, stat.cbSize.anon.LowPart, jpeg);
        GlobalUnlock(mem);
    } else {
        ok = false;
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
        (*(*stream).lpVtbl).Release,
    )(stream);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn picture_jpeg(picture: *mut Json, pixels: *mut u8, w: i32, h: i32) -> bool {
    if picture.is_null() || pixels.is_null() || w < 1 || h < 1 || w > 4096 || h > 4096 {
        return false;
    }
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let options: *mut Json = node(OBJECT);
    setstr(
        options,
        c"format".as_ptr().cast_mut(),
        c"jpg".as_ptr().cast_mut(),
    );
    setnum(options, c"quality".as_ptr().cast_mut(), 88.0f64);
    let ok: bool = (CoCreateInstance(
        &raw mut CLSID_WICImagingFactory2,
        null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut IID_IWICImagingFactory,
        &raw mut factory as *mut *mut c_void,
    ) >= 0
        && (embed_picture(
            picture,
            image_stream(factory, pixels, w as u32, h as u32, false, options),
            true,
        ) as i32)
            != 0);
    drop(options);
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn import_picture(
    path: *mut u16,
    picture: *mut Json,
    limit: i32,
    average: *mut u32,
) -> bool {
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    if GetFileAttributesExW(path, GetFileExInfoStandard, &raw mut info as *mut c_void) == 0
        || info.nFileSizeHigh != 0
        || info.nFileSizeLow > 64u32 * 1024u32 * 1024u32
    {
        return false;
    }
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let mut decoder: *mut IWICBitmapDecoder = null_mut::<IWICBitmapDecoder>();
    let mut pixels: *mut u32 = null_mut::<u32>();
    let mut w: i32 = 0;
    let mut h: i32 = 0;
    let mut ok: bool = (CoCreateInstance(
        &raw mut CLSID_WICImagingFactory2,
        null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut IID_IWICImagingFactory,
        &raw mut factory as *mut *mut c_void,
    ) >= 0);
    let extension: *mut u16 = wcsrchr(path, 46u16);
    if (ok as i32) != 0 && !extension.is_null() && _wcsicmp(extension, wide_ptr!(".svg")) == 0 {
        ok = svg_picture(
            factory,
            path,
            limit,
            &raw mut pixels,
            &raw mut w,
            &raw mut h,
        );
    } else if ok {
        ok = (transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICImagingFactory,
                *mut u16,
                *mut _GUID,
                u32,
                i32,
                *mut *mut IWICBitmapDecoder,
            ) -> i32,
        >((*(*factory).lpVtbl).CreateDecoderFromFilename)(
            factory,
            path,
            null_mut::<_GUID>(),
            2147483648u32,
            WICDecodeMetadataCacheOnDemand,
            &raw mut decoder,
        ) >= 0
            && (read_bitmap(
                factory,
                decoder,
                limit,
                &raw mut pixels,
                &raw mut w,
                &raw mut h,
            ) as i32)
                != 0);
    }
    if ok {
        ok = embed_picture(
            picture,
            bitmap_png(factory, pixels as *mut u8, w as u32, h as u32, true),
            false,
        );
    }
    if ok {
        let name: *mut u16 = wcsrchr(path, 92u16);
        let mut label: [i8; 1024] = [0; 1024];
        if (WideCharToMultiByte(
            65001u32,
            0u32,
            if !name.is_null() {
                name.offset(1isize)
            } else {
                path
            },
            -1i32,
            &raw mut label as *mut i8,
            (size_of::<[i8; 1024]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) <= 0)
        {
            strcpy(
                &raw mut label as *mut i8,
                c"Imported image".as_ptr().cast_mut(),
            );
        }
        setstr(
            picture,
            c"name".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
        );
        setnum(picture, c"width".as_ptr().cast_mut(), w as f64);
        setnum(picture, c"height".as_ptr().cast_mut(), h as f64);
        if !average.is_null() {
            let mut red: u64 = 0u64;
            let mut green: u64 = 0u64;
            let mut blue: u64 = 0u64;
            let mut total: u64 = 0u64;
            {
                let mut i: i32 = 0;
                while i < w * h {
                    {
                        let c: u32 = *pixels.offset(i as isize);
                        let a: u32 = c >> 24;
                        total += a as u64;
                        red += (a * ((c >> 16) & 255u32)) as u64;
                        green += (a * ((c >> 8) & 255u32)) as u64;
                        blue += (a * (c & 255u32)) as u64;
                    }
                    i += 1;
                }
            }
            (*average) = (if total != 0 {
                (((((red / total) << 16) | ((green / total) << 8)) | (blue / total)) as u32)
            } else {
                16777215u32
            });
        }
    }
    free(pixels as *mut c_void);
    if !decoder.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapDecoder) -> u32>(
            (*(*decoder).lpVtbl).Release,
        )(decoder);
    }
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn decode_picture(
    picture: *mut Json,
    limit: i32,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    (*pixels) = null_mut::<u32>();
    (*width) = {
        let value = 0;
        (*height) = value;
        value
    };
    let url: *mut i8 = text(picture, c"dataUrl".as_ptr().cast_mut());
    let key: *mut i8 = strstr(url, c";base64,".as_ptr().cast_mut());
    if key.is_null()
        || strncmp(url, c"data:image/".as_ptr().cast_mut(), 11usize) != 0
        || key.offset_from(url) > 72isize
    {
        return false;
    }
    let src: *mut i8 = key.offset(8isize);
    let len: usize = strlen(src);
    let mut bytes: u32 = 0u32;
    if (len == 0
        || len > ((16u32 * 1024u32 * 1024u32) as usize)
        || CryptStringToBinaryA(
            src,
            len as u32,
            1u32,
            null_mut::<u8>(),
            &raw mut bytes,
            null_mut::<u32>(),
            null_mut::<u32>(),
        ) == 0
        || bytes == 0)
    {
        return false;
    }
    let raw: *mut u8 = (resize(null_mut::<c_void>(), bytes as usize) as *mut u8);
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let mut decoder: *mut IWICBitmapDecoder = null_mut::<IWICBitmapDecoder>();
    let mut stream: *mut IWICStream = null_mut::<IWICStream>();
    let ok: bool = (CryptStringToBinaryA(
        src,
        len as u32,
        1u32,
        raw,
        &raw mut bytes,
        null_mut::<u32>(),
        null_mut::<u32>(),
    ) != 0
        && CoCreateInstance(
            &raw mut CLSID_WICImagingFactory2,
            null_mut::<IUnknown>(),
            CLSCTX_INPROC_SERVER as u32,
            &raw mut IID_IWICImagingFactory,
            &raw mut factory as *mut *mut c_void,
        ) >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut IWICImagingFactory, *mut *mut IWICStream) -> i32,
        >((*(*factory).lpVtbl).CreateStream)(factory, &raw mut stream)
            >= 0
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICStream, *mut u8, u32) -> i32>(
            (*(*stream).lpVtbl).InitializeFromMemory,
        )(stream, raw, bytes)
            >= 0
        && transmute::<
            *mut c_void,
            unsafe extern "C" fn(
                *mut IWICImagingFactory,
                *mut IStream,
                *mut _GUID,
                i32,
                *mut *mut IWICBitmapDecoder,
            ) -> i32,
        >((*(*factory).lpVtbl).CreateDecoderFromStream)(
            factory,
            stream as *mut IStream,
            null_mut::<_GUID>(),
            WICDecodeMetadataCacheOnDemand,
            &raw mut decoder,
        ) >= 0
        && (read_bitmap(factory, decoder, limit, pixels, width, height) as i32) != 0);
    if !decoder.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICBitmapDecoder) -> u32>(
            (*(*decoder).lpVtbl).Release,
        )(decoder);
    }
    if !stream.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICStream) -> u32>(
            (*(*stream).lpVtbl).Release,
        )(stream);
    }
    if !factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    free(raw as *mut c_void);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PictureTile {
    pub key: u64,
    pub age: u64,
    pub u: V,
    pub v: V,
    pub mono: bool,
    pub width: i32,
    pub height: i32,
    pub bitmap: *mut c_void,
}
const TILE_BYTES: i32 = 33554432;
static mut tiles: [PictureTile; 32] = unsafe { [zeroed::<PictureTile>(); 32] };
static mut picture_age: u64 = unsafe { 0 };
static mut tile_total: usize = unsafe { 0 };
unsafe fn release_tile(tile: *mut PictureTile) {
    if !(*tile).bitmap.is_null() {
        DeleteObject((*tile).bitmap);
    }
    tile_total -= ((*tile).width as usize) * ((*tile).height as usize) * 4usize;
    (*tile) = zeroed::<PictureTile>();
}

#[no_mangle]
pub unsafe extern "C" fn clear_plan_pictures() {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[PictureTile; 32]>() / size_of::<PictureTile>()) as i32)) {
            release_tile((&raw mut tiles as *mut PictureTile).offset(i as isize));
            i += 1;
        }
    }
    picture_age = 0u64;
}

unsafe fn tile_slot(bytes: usize) -> *mut PictureTile {
    loop {
        let mut empty: *mut PictureTile = null_mut::<PictureTile>();
        let mut oldest: *mut PictureTile = null_mut::<PictureTile>();
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[PictureTile; 32]>() / size_of::<PictureTile>()) as i32)) {
                {
                    let t: *mut PictureTile =
                        (&raw mut tiles as *mut PictureTile).offset(i as isize);
                    if (*t).age == 0 {
                        empty = t;
                    } else if oldest.is_null() || (*t).age < (*oldest).age {
                        oldest = t;
                    }
                }
                i += 1;
            }
        }
        if (!empty.is_null() && bytes + tile_total <= (TILE_BYTES as usize)) {
            return empty;
        }
        if oldest.is_null() {
            return null_mut::<PictureTile>();
        }
        release_tile(oldest);
    }
}

unsafe fn picture_color(
    dst: *mut u8,
    source: *mut u8,
    w: i32,
    h: i32,
    mut x: f64,
    mut y: f64,
    mono: bool,
) {
    if x < 0.0f64 || x >= 1.0f64 || y < 0.0f64 || y >= 1.0f64 {
        memset(dst as *mut c_void, 0, 4usize);
        return;
    }
    x = clamp(x * (w as f64) - 0.5f64, 0.0f64, (w - 1) as f64);
    y = clamp(y * (h as f64) - 0.5f64, 0.0f64, (h - 1) as f64);
    let ix: i32 = x as i32;
    let iy: i32 = y as i32;
    let dx: i32 = if ix + 1 < w { 4 } else { 0 };
    let dy: i32 = if iy + 1 < h { (w * 4) } else { 0 };
    let mut p: *mut u8 = source.offset((4 * (iy * w + ix)) as isize);
    x -= ix as f64;
    y -= iy as f64;
    {
        let mut k: i32 = 0;
        while k < 4 {
            {
                let top: f64 = ((*p.offset(0isize) as i32) as f64)
                    + x * (((*p.offset(dx as isize) as i32) - (*p.offset(0isize) as i32)) as f64);
                let bottom: f64 = ((*p.offset(dy as isize) as i32) as f64)
                    + x * (((*p.offset((dy + dx) as isize) as i32)
                        - (*p.offset(dy as isize) as i32)) as f64);
                (*dst.offset(k as isize)) = (top + y * (bottom - top) + 0.5f64) as u8;
            }
            {
                k += 1;
                p = p.add(1)
            };
        }
    }
    if mono {
        (*dst.offset(0isize)) = {
            let value = {
                let value = ((29 * (*dst.offset(0isize) as i32)
                    + 150 * (*dst.offset(1isize) as i32)
                    + 77 * (*dst.offset(2isize) as i32)
                    + 128)
                    >> 8) as u8;
                (*dst.offset(2isize)) = value;
                value
            };
            (*dst.offset(1isize)) = value;
            value
        };
    }
}

unsafe fn picture_tile(picture: *mut Json, u: V, axis: V, mono: bool) -> *mut PictureTile {
    let key: u64 = json_stamp(0u64, get(picture, c"dataUrl".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[PictureTile; 32]>() / size_of::<PictureTile>()) as i32)) {
            {
                let t: *mut PictureTile = (&raw mut tiles as *mut PictureTile).offset(i as isize);
                if ((*t).age != 0
                    && (*t).key == key
                    && ((*t).mono as i32) == (mono as i32)
                    && dist(u, (*t).u) < 1e-08f64
                    && dist(axis, (*t).v) < 1e-08f64)
                {
                    (*t).age = {
                        let place = &raw mut picture_age;
                        *place += 1;
                        *place
                    };
                    return t;
                }
            }
            i += 1;
        }
    }
    let mut pixels: *mut u32 = null_mut::<u32>();
    let mut w: i32 = 0;
    let mut h: i32 = 0;
    if !decode_picture(picture, 2048, &raw mut pixels, &raw mut w, &raw mut h) {
        let bad: *mut PictureTile = tile_slot(0usize);
        if !bad.is_null() {
            (*bad) = PictureTile {
                key: key,
                age: {
                    let place = &raw mut picture_age;
                    *place += 1;
                    *place
                },
                u: u,
                v: axis,
                mono: mono,
                ..zeroed()
            };
        }
        return null_mut::<PictureTile>();
    }
    let width: f64 = fabs(u.x) + fabs(axis.x);
    let height: f64 = fabs(u.y) + fabs(axis.y);
    let density: f64 = fmin(
        2048.0f64 / fmax(width, height),
        fmax((w as f64) / length(u), (h as f64) / length(axis)),
    );
    let tw: i32 = clamp(round(width * density), 1.0f64, 2048.0f64) as i32;
    let th: i32 = clamp(round(height * density), 1.0f64, 2048.0f64) as i32;
    let bytes: usize = (tw as usize) * (th as usize) * 4usize;
    let tile: *mut PictureTile = tile_slot(bytes);
    let mut info: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    info.bmiHeader = tagBITMAPINFOHEADER {
        biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
        biWidth: tw,
        biHeight: -th,
        biPlanes: 1u16,
        biBitCount: 32u16,
        ..zeroed()
    };
    let mut dst: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = if !tile.is_null() {
        CreateDIBSection(
            null_mut::<c_void>(),
            &raw mut info,
            0u32,
            &raw mut dst,
            null_mut::<c_void>(),
            0u32,
        )
    } else {
        null_mut::<c_void>()
    };
    if bitmap.is_null() {
        free(pixels as *mut c_void);
        return null_mut::<PictureTile>();
    }
    let raw: *mut u8 = pixels as *mut u8;
    {
        let mut i: i32 = 0;
        while i < w * h {
            {
                let p: *mut u8 = raw.offset((4 * i) as isize);
                if ((*p.offset(3isize) as i32) < 255) {
                    {
                        let mut j: i32 = 0;
                        while j < 3 {
                            (*p.offset(j as isize)) = (((*p.offset(j as isize) as i32)
                                * (*p.offset(3isize) as i32)
                                + 127)
                                / 255) as u8;
                            j += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    if !mono
        && tw == w
        && th == h
        && u.x > 0.0f64
        && axis.y > 0.0f64
        && fabs(u.y) + fabs(axis.x) < 1e-12f64
    {
        memcpy(dst, pixels as *mut c_void, bytes);
    } else {
        let det: f64 = cross(u, axis);
        let x0: f64 = fmin(u.x, 0.0f64) + fmin(axis.x, 0.0f64);
        let y0: f64 = fmin(u.y, 0.0f64) + fmin(axis.y, 0.0f64);
        {
            let mut i: i32 = 0;
            while i < th {
                {
                    let mut p: V = v(
                        x0 + (0.5f64 * width) / (tw as f64),
                        y0 + (((i as f64) + 0.5f64) * height) / (th as f64),
                    );
                    {
                        let mut j: i32 = 0;
                        while j < tw {
                            picture_color(
                                (dst as *mut u8).offset((4 * (i * tw + j)) as isize),
                                raw,
                                w,
                                h,
                                cross(p, axis) / det,
                                cross(u, p) / det,
                                mono,
                            );
                            {
                                j += 1;
                                p.x += width / (tw as f64)
                            };
                        }
                    }
                }
                i += 1;
            }
        }
    }
    free(pixels as *mut c_void);
    tile_total += bytes;
    (*tile) = PictureTile {
        key: key,
        age: {
            let place = &raw mut picture_age;
            *place += 1;
            *place
        },
        u: u,
        v: axis,
        mono: mono,
        width: tw,
        height: th,
        bitmap: bitmap,
    };
    return tile;
}

#[no_mangle]
pub unsafe extern "C" fn draw_plan_picture(
    dc: *mut c_void,
    picture: *mut Json,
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
    if GetObjectType(dc) != 12u32 && RectVisible(dc, &raw mut rect) == 0 {
        return true;
    }
    let tile: *mut PictureTile = picture_tile(
        picture,
        mul(u, 1.0f64 / span),
        mul(axis, 1.0f64 / span),
        mono,
    );
    if tile.is_null() || (*tile).bitmap.is_null() {
        return false;
    }
    let src: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    let old: *mut c_void = if !src.is_null() {
        SelectObject(src, (*tile).bitmap)
    } else {
        null_mut::<c_void>()
    };
    let ok: bool = !old.is_null()
        && AlphaBlend(
            dc,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            src,
            0,
            0,
            (*tile).width,
            (*tile).height,
            _BLENDFUNCTION {
                BlendOp: 0u8,
                BlendFlags: 0u8,
                SourceConstantAlpha: 255u8,
                AlphaFormat: 1u8,
            },
        ) != 0;
    if !old.is_null() {
        SelectObject(src, old);
    }
    if !src.is_null() {
        DeleteDC(src);
    }
    return ok;
}

/* Texture coordinates are inches before rotation and repeat. A shared origin
keeps the bond aligned where two pieces of the same wall meet. */

unsafe fn frac(x: f64) -> f64 {
    return x - floor(x);
}

unsafe fn modulus(x: f64, period: f64) -> f64 {
    return frac(x / period) * period;
}

unsafe fn distance_to_line(x: f64, period: f64) -> f64 {
    return fabs(remainder(x, period));
}

unsafe fn texture_units(params: *mut Json, key: *mut i8, fallback: i32) -> i32 {
    return clamp(
        round(number(params, key, fallback as f64)),
        1.0f64,
        1024.0f64,
    ) as i32;
}

unsafe fn component(object: *mut Json, key: *mut i8, i: i32, fallback: f64) -> f64 {
    let x: *mut Json = at(get(object, key), i);
    return if !x.is_null() && (*x).kind == NUMBER {
        (*x).number
    } else {
        fallback
    };
}

#[no_mangle]
pub unsafe extern "C" fn material_pattern(m: *mut Json) -> *mut Json {
    let explicit0: *mut Json = get(m, c"pattern".as_ptr().cast_mut());
    if (*text(explicit0, c"type".as_ptr().cast_mut())) != 0 {
        return copy(explicit0);
    }
    let p: *mut Json = node(OBJECT);
    let par: *mut Json = get(m, c"textureParams".as_ptr().cast_mut());
    let tw: f64 = component(m, c"tile".as_ptr().cast_mut(), 0, 48.0f64);
    let th: f64 = component(m, c"tile".as_ptr().cast_mut(), 1, 48.0f64);
    let mut w: f64 = 12.0f64;
    let mut h: f64 = 12.0f64;
    let mut turn: f64 = num(m, c"angle".as_ptr().cast_mut());
    let key: *mut i8 = text(m, c"texture".as_ptr().cast_mut());
    let mut type_: *mut i8 = c"none".as_ptr().cast_mut();
    if strcmp(key, c"brick".as_ptr().cast_mut()) == 0 {
        type_ = if (is(
            par,
            c"bond".as_ptr().cast_mut(),
            c"stack".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"grid".as_ptr().cast_mut()
        } else {
            c"brick".as_ptr().cast_mut()
        };
        w = tw / (texture_units(par, c"cols".as_ptr().cast_mut(), 4) as f64);
        h = th / (texture_units(par, c"courses".as_ptr().cast_mut(), 12) as f64);
    } else if strcmp(key, c"subway".as_ptr().cast_mut()) == 0
        || (strcmp(key, c"pavers".as_ptr().cast_mut()) == 0
            && !is(
                par,
                c"pattern".as_ptr().cast_mut(),
                c"herringbone".as_ptr().cast_mut(),
            ))
    {
        type_ = c"brick".as_ptr().cast_mut();
        w = tw / (texture_units(par, c"cols".as_ptr().cast_mut(), 4) as f64);
        h = th / (texture_units(par, c"rows".as_ptr().cast_mut(), 8) as f64);
    } else if strcmp(key, c"tile-grid".as_ptr().cast_mut()) == 0
        || strcmp(key, c"checker".as_ptr().cast_mut()) == 0
    {
        type_ = c"tile".as_ptr().cast_mut();
        w = tw / (texture_units(par, c"cols".as_ptr().cast_mut(), 2) as f64);
        h = th / (texture_units(par, c"rows".as_ptr().cast_mut(), 2) as f64);
    } else if strcmp(key, c"hex-tile".as_ptr().cast_mut()) == 0
        || strcmp(key, c"penny-tile".as_ptr().cast_mut()) == 0
    {
        type_ = c"tile".as_ptr().cast_mut();
        w = tw / 4.0f64;
        h = th / 4.0f64;
    } else if strcmp(key, c"ashlar".as_ptr().cast_mut()) == 0
        || strcmp(key, c"ledgestone".as_ptr().cast_mut()) == 0
    {
        let ash: bool = strcmp(key, c"ashlar".as_ptr().cast_mut()) == 0;
        type_ = c"grid-offset".as_ptr().cast_mut();
        h = th
            / (texture_units(
                par,
                c"courses".as_ptr().cast_mut(),
                if (ash as i32) != 0 { 6 } else { 20 },
            ) as f64);
        w = h * (if (ash as i32) != 0 { 2.2f64 } else { 7.0f64 });
        setnum(
            p,
            c"rowOffset".as_ptr().cast_mut(),
            if (ash as i32) != 0 { 0.5f64 } else { 0.37f64 },
        );
    } else if strcmp(key, c"fieldstone".as_ptr().cast_mut()) == 0 {
        type_ = c"stone".as_ptr().cast_mut();
        w = {
            let value = tw / (texture_units(par, c"cells".as_ptr().cast_mut(), 6) as f64);
            h = value;
            value
        };
    } else if strcmp(key, c"shingles".as_ptr().cast_mut()) == 0
        || strcmp(key, c"slate".as_ptr().cast_mut()) == 0
        || strcmp(key, c"cedar-shake".as_ptr().cast_mut()) == 0
    {
        type_ = c"shingles".as_ptr().cast_mut();
        h = th / (texture_units(par, c"rows".as_ptr().cast_mut(), 8) as f64);
        w = tw
            / ((if strcmp(key, c"shingles".as_ptr().cast_mut()) == 0 {
                texture_units(par, c"tabs".as_ptr().cast_mut(), 3)
            } else {
                (if strcmp(key, c"slate".as_ptr().cast_mut()) == 0 {
                    texture_units(par, c"cols".as_ptr().cast_mut(), 4)
                } else {
                    6
                })
            }) as f64);
    } else if strcmp(key, c"barrel-tile".as_ptr().cast_mut()) == 0 {
        type_ = c"grid".as_ptr().cast_mut();
        w = tw / (texture_units(par, c"cols".as_ptr().cast_mut(), 6) as f64);
        h = th / (texture_units(par, c"rows".as_ptr().cast_mut(), 5) as f64);
    } else if strcmp(key, c"standing-seam".as_ptr().cast_mut()) == 0
        || strcmp(key, c"board-batten".as_ptr().cast_mut()) == 0
    {
        type_ = c"lines".as_ptr().cast_mut();
        w = {
            let value = tw
                / (texture_units(
                    par,
                    if strcmp(key, c"standing-seam".as_ptr().cast_mut()) == 0 {
                        c"panels".as_ptr().cast_mut()
                    } else {
                        c"battens".as_ptr().cast_mut()
                    },
                    3,
                ) as f64);
            h = value;
            value
        };
        turn = modulus(turn + 90.0f64, 360.0f64);
    } else if strcmp(key, c"lap-siding".as_ptr().cast_mut()) == 0
        || strcmp(key, c"log".as_ptr().cast_mut()) == 0
    {
        type_ = c"siding".as_ptr().cast_mut();
        w = {
            let value = th
                / ((if strcmp(key, c"log".as_ptr().cast_mut()) == 0 {
                    texture_units(par, c"rows".as_ptr().cast_mut(), 6)
                } else {
                    texture_units(par, c"boards".as_ptr().cast_mut(), 8)
                }) as f64);
            h = value;
            value
        };
    } else if strcmp(key, c"wood-planks".as_ptr().cast_mut()) == 0 {
        type_ = c"grid-offset".as_ptr().cast_mut();
        w = tw / 2.0f64;
        h = th
            / (texture_units(
                par,
                c"planks".as_ptr().cast_mut(),
                texture_units(par, c"rows".as_ptr().cast_mut(), 16),
            ) as f64);
        setnum(p, c"rowOffset".as_ptr().cast_mut(), 0.37f64);
    } else if strcmp(key, c"pavers".as_ptr().cast_mut()) == 0
        || strcmp(key, c"herringbone".as_ptr().cast_mut()) == 0
    {
        type_ = c"herringbone".as_ptr().cast_mut();
        h = th / ((texture_units(par, c"rows".as_ptr().cast_mut(), 8) as f64) * sqrt(2.0f64));
        w = h
            * ((if strcmp(key, c"pavers".as_ptr().cast_mut()) == 0 {
                2
            } else {
                texture_units(par, c"ratio".as_ptr().cast_mut(), 4)
            }) as f64);
    } else if strcmp(key, c"concrete".as_ptr().cast_mut()) == 0
        || strcmp(key, c"broom".as_ptr().cast_mut()) == 0
        || strcmp(key, c"stucco".as_ptr().cast_mut()) == 0
        || strcmp(key, c"asphalt".as_ptr().cast_mut()) == 0
        || strcmp(key, c"terrazzo".as_ptr().cast_mut()) == 0
    {
        type_ = c"concrete".as_ptr().cast_mut();
        w = {
            let value = 6.0f64;
            h = value;
            value
        };
    } else if strcmp(key, c"gravel".as_ptr().cast_mut()) == 0
        || strcmp(key, c"soil".as_ptr().cast_mut()) == 0
    {
        type_ = c"sand".as_ptr().cast_mut();
        w = {
            let value = 3.0f64;
            h = value;
            value
        };
    }
    setstr(p, c"type".as_ptr().cast_mut(), type_);
    setnum(
        p,
        c"width".as_ptr().cast_mut(),
        round(w * 1000.0f64) / 1000.0f64,
    );
    setnum(
        p,
        c"height".as_ptr().cast_mut(),
        round(h * 1000.0f64) / 1000.0f64,
    );
    if !(strcmp(type_, c"none".as_ptr().cast_mut()) == 0) {
        if turn != 0.0 {
            setnum(p, c"angle".as_ptr().cast_mut(), turn);
        }
        if component(m, c"offset".as_ptr().cast_mut(), 0, 0.0f64) != 0.0
            || component(m, c"offset".as_ptr().cast_mut(), 1, 0.0f64) != 0.0
        {
            put(
                p,
                c"offset".as_ptr().cast_mut(),
                copy(get(m, c"offset".as_ptr().cast_mut())),
            );
        }
    }
    return p;
}

#[no_mangle]
pub unsafe extern "C" fn hash3(x: i32, y: i32, seed: u32) -> f64 {
    let mut h: u32 = (((x as u32) * 668265261u32) ^ ((y as u32) * 374761393u32))
        ^ ((seed + 1013904242u32) * 2654435761u32);
    h = (h ^ (h >> 15)) * 2246822507u32;
    h = (h ^ (h >> 13)) * 3266489909u32;
    return ((h ^ (h >> 16)) as f64) / 4294967296.0f64;
}

unsafe fn wrap_index(i: i32, d: i32) -> i32 {
    let j: i32 = i % d;
    return if j < 0 { (j + d) } else { j };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Cell {
    pub point: V,
    pub edge: f64,
    pub r: f64,
}
unsafe fn sample_cells(u: f64, t: f64, cols: i32, rows: i32, seed: u32, jitter: f64) -> Cell {
    let x: f64 = frac(u) * (cols as f64);
    let y: f64 = frac(t) * (rows as f64);
    let mut best: f64 = f64::INFINITY;
    let mut b: i32 = 0;
    let mut k: i32 = 0;
    let mut offset: [V; 9] = [zeroed::<V>(); 9];
    let mut result: Cell = zeroed::<Cell>();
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
                            y - (j as f64) - 0.5f64 - (hash3(a, c, seed + 1u32) - 0.5f64) * jitter,
                        );
                        let d: f64 = dot(delta, delta);
                        (*(&raw mut offset as *mut V).offset(k as isize)) = delta;
                        if d < best {
                            best = d;
                            b = k;
                            result.r = hash3(a, c, seed + 2u32);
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
                let len: f64 = dist(
                    *(&raw mut offset as *mut V).offset(i as isize),
                    *(&raw mut offset as *mut V).offset(b as isize),
                );
                if len > 1e-10f64 {
                    result.edge = fmin(
                        result.edge,
                        (dot(
                            *(&raw mut offset as *mut V).offset(i as isize),
                            *(&raw mut offset as *mut V).offset(i as isize),
                        ) - best)
                            / (2.0f64 * len),
                    );
                }
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn herringbone(x: f64, y: f64, mut rows: i32, ratio: i32) -> Plank {
    rows = (((rows + ratio) - 1) / ratio) * ratio;
    let w: f64 = 1.0f64 / ((rows as f64) * sqrt(2.0f64));
    let l: f64 = w * (ratio as f64);
    let a: f64 = (x + y) / sqrt(2.0f64);
    let b: f64 = (y - x) / sqrt(2.0f64);
    let m0: i32 = floor(((a - b) + w + l) / (2.0f64 * l)) as i32;
    let bands: i32 = rows / ratio;
    let mut tries: [i32; 4] = [0, -1i32, 1, -2i32];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let m: i32 = m0 + (*(&raw mut tries as *mut i32).offset(i as isize));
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
    return zeroed::<Plank>();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Pattern {
    pub type_: *mut i8,
    pub tile: V,
    pub w: f64,
    pub h: f64,
    pub shift: f64,
    pub ratio: i32,
}
unsafe fn pattern_info(pat: *mut Json) -> Pattern {
    let type_: *mut i8 = text(pat, c"type".as_ptr().cast_mut());
    let w: f64 = clamp(
        number(pat, c"width".as_ptr().cast_mut(), 12.0f64),
        0.05f64,
        10000.0f64,
    );
    let h: f64 = clamp(
        number(pat, c"height".as_ptr().cast_mut(), 12.0f64),
        0.05f64,
        10000.0f64,
    );
    let mut a: Pattern = Pattern {
        type_: type_,
        tile: V { x: w, y: h },
        w: w,
        h: h,
        shift: number(pat, c"rowOffset".as_ptr().cast_mut(), 0.5f64),
        ratio: clamp(round(w / h), 1.0f64, 12.0f64) as i32,
    };
    if strcmp(type_, c"lines".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"crosshatch".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"siding".as_ptr().cast_mut()) == 0
    {
        a.tile.y = w;
    } else if strcmp(type_, c"brick".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"grid-offset".as_ptr().cast_mut()) == 0
    {
        a.tile.y = h * 2.0f64;
    } else if strcmp(type_, c"shingles".as_ptr().cast_mut()) == 0 {
        a.tile.y = h * 3.0f64;
    } else if strcmp(type_, c"grid-step".as_ptr().cast_mut()) == 0 {
        let shift: f64 = frac(number(pat, c"rowOffset".as_ptr().cast_mut(), 0.25f64));
        let n: f64 = if shift < 1e-06f64 {
            1.0f64
        } else {
            clamp(round(1.0f64 / shift), 1.0f64, 24.0f64)
        };
        a.tile.y = h * n;
        a.shift = 1.0f64 / n;
    } else if strcmp(type_, c"herringbone".as_ptr().cast_mut()) == 0 {
        a.tile.x = {
            let value = (a.ratio as f64) * h * sqrt(2.0f64);
            a.tile.y = value;
            value
        };
    } else if strcmp(type_, c"stone".as_ptr().cast_mut()) == 0 {
        a.tile.x = {
            let value = 4.0f64 * w;
            a.tile.y = value;
            value
        };
    } else if strcmp(type_, c"concrete".as_ptr().cast_mut()) == 0 {
        a.tile.x = {
            let value = 8.0f64 * w;
            a.tile.y = value;
            value
        };
    } else if strcmp(type_, c"sand".as_ptr().cast_mut()) == 0 {
        a.tile.x = {
            let value = 6.0f64 * w;
            a.tile.y = value;
            value
        };
    }
    return a;
}

unsafe fn line_distance(a: Pattern, pos: V) -> f64 {
    let type_: *mut i8 = a.type_;
    let mut x: f64 = pos.x;
    let y: f64 = pos.y;
    let w: f64 = a.w;
    let h: f64 = a.h;
    if strcmp(type_, c"none".as_ptr().cast_mut()) == 0 {
        return f64::INFINITY;
    }
    if strcmp(type_, c"lines".as_ptr().cast_mut()) == 0 {
        return distance_to_line(y, w);
    }
    if strcmp(type_, c"crosshatch".as_ptr().cast_mut()) == 0 {
        return fmin(distance_to_line(x - y, w), distance_to_line(x + y, w)) / sqrt(2.0f64);
    }
    if strcmp(type_, c"siding".as_ptr().cast_mut()) == 0 {
        return fmin(
            distance_to_line(y, w),
            fabs(modulus(y, w) - fmin(0.75f64, w * 0.12f64)),
        );
    }
    let u: f64 = frac(x / a.tile.x);
    let t: f64 = frac(y / a.tile.y);
    if strcmp(type_, c"herringbone".as_ptr().cast_mut()) == 0 {
        return herringbone(u, t, a.ratio, a.ratio).edge * a.tile.x;
    }
    if strcmp(type_, c"stone".as_ptr().cast_mut()) == 0 {
        return sample_cells(u, t, 4, 4, 23u32, 0.9f64).edge * w;
    }
    if strcmp(type_, c"sand".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"concrete".as_ptr().cast_mut()) == 0
    {
        let sand: bool = strcmp(type_, c"sand".as_ptr().cast_mut()) == 0;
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
    if strcmp(type_, c"brick".as_ptr().cast_mut()) == 0 {
        x -= row * 0.5f64 * w;
    }
    if strcmp(type_, c"grid-offset".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"grid-step".as_ptr().cast_mut()) == 0
    {
        x -= row * a.shift * w;
    }
    if strcmp(type_, c"shingles".as_ptr().cast_mut()) == 0 {
        x -= (row * w) / 3.0f64;
    }
    return fmin(distance_to_line(x, w), distance_to_line(y, h));
}

#[no_mangle]
pub unsafe extern "C" fn pattern_distance(pat: *mut Json, pos: V) -> f64 {
    return line_distance(pattern_info(pat), pos);
}

unsafe fn interpolate(a: f64, b: f64, t: f64) -> f64 {
    return a + (b - a) * t;
}

unsafe fn ease(t: f64) -> f64 {
    return t * t * (3.0f64 - 2.0f64 * t);
}

unsafe fn noise(u: f64, t: f64, w: i32, h: i32, seed: u32) -> f64 {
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

unsafe fn mix_rgba(a: u32, b: u32, t: f64) -> u32 {
    let weight: u32 = clamp(256.0f64 * t + 0.5f64, 0.0f64, 256.0f64) as u32;
    let other: u32 = 256u32 - weight;
    return ((((a & 16711935u32) * other + (b & 16711935u32) * weight) >> 8) & 16711935u32)
        | ((((a >> 8) & 16711935u32) * other + ((b >> 8) & 16711935u32) * weight) & 4278255360u32);
}

unsafe fn scale_color(c: u32, scale: f64) -> u32 {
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

const ARTWORK: i32 = 0;
const AREA_RUG: i32 = 1;
const FLAMES: i32 = 2;
const WIRE_MESH: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
struct Generator {
    pub kind: i32,
    pub seed: u32,
    pub base: u32,
    pub style: *mut i8,
    pub core: bool,
}
unsafe fn generator_init(m: *mut Json, g: *mut Generator) -> bool {
    static mut ids: [*mut i8; 4] = unsafe {
        [
            c"furn-art".as_ptr().cast_mut(),
            c"furn-rug".as_ptr().cast_mut(),
            c"fx-flame".as_ptr().cast_mut(),
            c"chain-link".as_ptr().cast_mut(),
        ]
    };
    let mut k: i32 = 0;
    while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)
        && !is(
            m,
            c"texture".as_ptr().cast_mut(),
            *(&raw mut ids as *mut *mut i8).offset(k as isize),
        ))
    {
        k += 1;
    }
    if (k >= ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
        return false;
    }
    let a: *mut Json = get(m, c"textureParams".as_ptr().cast_mut());
    (*g).kind = k;
    (*g).style = text(a, c"style".as_ptr().cast_mut());
    (*g).core = flag(a, c"core".as_ptr().cast_mut());
    (*g).seed = (clamp(
        num(a, c"seed".as_ptr().cast_mut()),
        -2147483647i32 as f64,
        2147483647.0f64,
    ) as i32) as u32;
    (*g).base = color(
        text(m, c"color".as_ptr().cast_mut()),
        color(text(a, c"color".as_ptr().cast_mut()), 14140594u32),
    );
    return true;
}

unsafe fn next_sample(seed: *mut u64) -> f64 {
    (*seed) = ((*seed) * 16807u64) % 2147483647u64;
    return (*seed as f64) / 2147483647.0f64;
}

unsafe fn art_pixel(g: *mut Generator, x: f64, y: f64) -> u32 {
    let mut seed: u64 = (if (*g).seed != 0 { (*g).seed } else { 7u32 }) as u64;
    if strcmp((*g).style, c"landscape".as_ptr().cast_mut()) == 0 {
        let mut c: u32 = mix_rgba(10470361u32, 15916224u32, y / 300.0f64);
        if hypot(x - 360.0f64, y - 170.0f64) < 34.0f64 {
            c = mix_rgba(c, 16773330u32, 0.9f64);
        }
        static mut hills: [u32; 4] = unsafe { [8231562u32, 6258536u32, 4679248u32, 3428413u32] };
        {
            let mut i: i32 = 0;
            while i < 4 {
                if y > ((250 + i * 55) as f64)
                    - sin(x / ((70 + i * 25) as f64) + (i as f64) * 1.7f64) * ((30 - i * 4) as f64)
                    - noise(x / 512.0f64, 0.1f64, 32, 1, (*g).seed + (i as u32)) * 6.0f64
                {
                    c = *(&raw mut hills as *mut u32).offset(i as isize);
                }
                i += 1;
            }
        }
        return c;
    }
    if strcmp((*g).style, c"geometric".as_ptr().cast_mut()) == 0 {
        let mut c: u32 = 15986662u32;
        static mut colors: [u32; 5] = unsafe {
            [
                2046559u32,
                13129021u32,
                15902017u32,
                2792847u32,
                15328213u32,
            ]
        };
        {
            let mut i: i32 = 0;
            'cycle2: while i < 9 {
                {
                    let dx: f64 = x - next_sample(&raw mut seed) * 400.0f64;
                    let dy: f64 = y - next_sample(&raw mut seed) * 400.0f64;
                    let s: f64 = 80.0f64 + next_sample(&raw mut seed) * 160.0f64;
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
                        c = *(&raw mut colors as *mut u32).offset((i % 5) as isize);
                    }
                }
                i += 1;
            }
        }
        return c;
    }
    static mut colors: [u32; 6] = unsafe {
        [
            14257779u32,
            4152948u32,
            13218428u32,
            9085851u32,
            3025704u32,
            15190453u32,
        ]
    };
    let mut c: u32 = 15722973u32;
    {
        let mut i: i32 = 0;
        while i < 14 {
            {
                let alpha: f64 = 0.55f64 + next_sample(&raw mut seed) * 0.4f64;
                let k: i32 = (next_sample(&raw mut seed) * 6.0f64) as i32;
                let dx: f64 = x - next_sample(&raw mut seed) * 512.0f64;
                let dy: f64 = y - next_sample(&raw mut seed) * 512.0f64;
                let w: f64 = 40.0f64 + next_sample(&raw mut seed) * 140.0f64;
                let h: f64 = 20.0f64 + next_sample(&raw mut seed) * 90.0f64;
                let q: V = rotate(
                    v(dx, dy),
                    (-next_sample(&raw mut seed)) * 3.141592653589793f64,
                );
                if (q.x * q.x) / (w * w) + (q.y * q.y) / (h * h) < 1.0f64 {
                    c = mix_rgba(c, *(&raw mut colors as *mut u32).offset(k as isize), alpha);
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

unsafe fn rug_pixel(g: *mut Generator, x: f64, y: f64) -> u32 {
    let dx: f64 = x - 256.0f64;
    let dy: f64 = y - 256.0f64;
    let d: f64 = hypot(dx, dy);
    if strcmp((*g).style, c"round".as_ptr().cast_mut()) == 0 {
        static mut rings: [u32; 7] = unsafe {
            [
                6122098u32,
                14998731u32,
                10182218u32,
                14998731u32,
                8161926u32,
                15722454u32,
                10182218u32,
            ]
        };
        let a: f64 = remainder(atan2(dy, dx), 3.141592653589793f64 / 6.0f64);
        if hypot((d * cos(a) - 60.0f64) / 22.0f64, (d * sin(a)) / 9.0f64) < 1.0f64 {
            return 13212234u32;
        }
        return *(&raw mut rings as *mut u32)
            .offset((clamp((256.0f64 - d) / 34.0f64, 0.0f64, 6.0f64) as i32) as isize);
    }
    if strcmp((*g).style, c"modern".as_ptr().cast_mut()) == 0 {
        static mut colors: [u32; 4] = unsafe { [3885658u32, 12167308u32, 9280143u32, 3885658u32] };
        {
            let mut i: i32 = 0;
            while i < 4 {
                if (y >= ((70 + i * 110) as f64)
                    && y < ((70 + i * 110 + (if (i % 2) != 0 { 18 } else { 42 })) as f64))
                {
                    return *(&raw mut colors as *mut u32).offset(i as isize);
                }
                i += 1;
            }
        }
        return 14275527u32;
    }
    if strcmp((*g).style, c"runner".as_ptr().cast_mut()) == 0 {
        if fabs(dx) > 220.0f64 || fabs(dy) > 236.0f64 {
            return 7227964u32;
        }
        if fabs(dx) > 192.0f64 || fabs(dy) > 212.0f64 {
            return 14932163u32;
        }
        if fabs(dx) / 44.0f64 + fabs(remainder(y - 90.0f64, 66.0f64)) / 26.0f64 < 1.0f64 {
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

unsafe fn flame_pixel(g: *mut Generator, x: f64, y: f64) -> u32 {
    static mut outer: [[f64; 3]; 7] = unsafe {
        [
            [0.5f64, 0.9f64, 0.26f64],
            [0.3f64, 0.66f64, 0.2f64],
            [0.7f64, 0.72f64, 0.2f64],
            [0.4f64, 0.5f64, 0.16f64],
            [0.6f64, 0.44f64, 0.16f64],
            [0.16f64, 0.36f64, 0.12f64],
            [0.84f64, 0.4f64, 0.12f64],
        ]
    };
    static mut inner: [[f64; 3]; 3] = unsafe {
        [
            [0.5f64, 0.62f64, 0.3f64],
            [0.38f64, 0.4f64, 0.18f64],
            [0.62f64, 0.45f64, 0.18f64],
        ]
    };
    let mut a: f64 = 0.0f64;
    let mut rgb: u32 = 0u32;
    let points: *mut [f64; 3] = if ((*g).core as i32) != 0 {
        (&raw mut inner as *mut [f64; 3])
    } else {
        (&raw mut outer as *mut [f64; 3])
    };
    let total: i32 = (if ((*g).core as i32) != 0 {
        ((size_of::<[[f64; 3]; 3]>() / size_of::<[f64; 3]>()) as i32)
    } else {
        ((size_of::<[[f64; 3]; 7]>() / size_of::<[f64; 3]>()) as i32)
    });
    {
        let mut i: i32 = 0;
        'cycle1: while i < total {
            {
                let pt0: *mut f64 = points.offset(i as isize) as *mut f64;
                let f: f64 = (0.96f64 - y) / ((*pt0.offset(1isize)) - 0.01f64);
                if f < 0.0f64 || f >= 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let w: f64 = (*pt0.offset(2isize))
                    * sqrt(1.0f64 - f)
                    * (0.15f64 + 0.75f64 * sin(pow(f, 0.6f64) * 3.141592653589793f64));
                let b: f64 = clamp(
                    0.5f64
                        + (w - fabs(
                            x - (*pt0.offset(0isize)) - f * (*pt0.offset(2isize)) * 0.12f64,
                        )) * 22.0f64,
                    0.0f64,
                    1.0f64,
                ) * (1.0f64 - f)
                    * (if ((*g).core as i32) != 0 {
                        0.9f64
                    } else {
                        0.75f64
                    });
                let c: u32 = if ((*g).core as i32) != 0 {
                    mix_rgba(16776422u32, 16750120u32, f)
                } else {
                    mix_rgba(16761946u32, 14830098u32, f * 1.42f64)
                };
                if b > 0.0f64 {
                    rgb = mix_rgba(rgb, c, b / (a + b));
                    a += b;
                }
            }
            i += 1;
        }
    }
    return (((clamp(a * 255.0f64, 0.0f64, 255.0f64) as u32) << 24) | rgb_times(rgb, (*g).base));
}

// Each triangle of an upright rectangular card spans the entire texture.

#[no_mangle]
pub unsafe extern "C" fn card_uv(p: V3, normal: V3, a: V3, b: V3, c: V3) -> V {
    let axis: V3 = V3 {
        x: normal.z,
        y: 0.0f64,
        z: -normal.x,
    };
    let mut q: [V3; 3] = [a, b, c];
    let mut left: f64 = f64::INFINITY;
    let mut right: f64 = -(1e+300f64 as f32) as f64;
    let mut low: f64 = f64::INFINITY;
    let mut high: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V3; 3]>() / size_of::<V3>()) as i32)) {
            {
                let x: f64 = dot3(*(&raw mut q as *mut V3).offset(i as isize), axis);
                left = fmin(left, x);
                right = fmax(right, x);
                low = fmin(low, (*(&raw mut q as *mut V3).offset(i as isize)).y);
                high = fmax(high, (*(&raw mut q as *mut V3).offset(i as isize)).y);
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
    pos = rotate(sub(pos, (*map).offset), -(*map).angle);
    return v(pos.x / (*map).tile.x, (-pos.y) / (*map).tile.y);
}

#[no_mangle]
pub unsafe extern "C" fn texture_color(map: *mut MaterialMap, uv: V) -> u32 {
    if ((*map).pixels.is_null()
        || !(fpclassify(2, 1, -1i32, -2i32, 0, uv.x as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, uv.y as f64) <= 0))
    {
        return (*map).color | 4278190080u32;
    }
    let w: i32 = (*map).width;
    let h: i32 = (*map).height;
    let x: f64 = frac(uv.x) * (w as f64) - 0.5f64;
    let y: f64 = frac(uv.y) * (h as f64) - 0.5f64;
    let i: i32 = wrap_index(floor(x) as i32, w);
    let j: i32 = wrap_index(floor(y) as i32, h);
    let ii: i32 = (i + 1) % w;
    let jj: i32 = (j + 1) % h;
    let buf: *mut u32 = (*map).pixels;
    return mix_rgba(
        mix_rgba(
            *buf.offset((j * w + i) as isize),
            *buf.offset((j * w + ii) as isize),
            frac(x),
        ),
        mix_rgba(
            *buf.offset((jj * w + i) as isize),
            *buf.offset((jj * w + ii) as isize),
            frac(x),
        ),
        frac(y),
    );
}

#[no_mangle]
pub unsafe extern "C" fn texture_height(m: *mut MaterialMap, uv: V) -> f64 {
    if (*m).relief.is_null() {
        let c: u32 = texture_color(m, uv);
        return (0.299f64 * (((c >> 16) & 255u32) as f64)
            + 0.587f64 * (((c >> 8) & 255u32) as f64)
            + 0.114f64 * ((c & 255u32) as f64))
            / 255.0f64;
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, uv.x as f64) <= 0)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, uv.y as f64) <= 0))
    {
        return 0.5f64;
    }
    let x: f64 = frac(uv.x) * ((*m).width as f64) - 0.5f64;
    let y: f64 = frac(uv.y) * ((*m).height as f64) - 0.5f64;
    let i: i32 = wrap_index(floor(x) as i32, (*m).width);
    let j: i32 = wrap_index(floor(y) as i32, (*m).height);
    let ii: i32 = (i + 1) % (*m).width;
    let jj: i32 = (j + 1) % (*m).height;
    let a: *mut u8 = (*m).relief.offset((j * (*m).width) as isize);
    let b: *mut u8 = (*m).relief.offset((jj * (*m).width) as isize);
    return interpolate(
        interpolate(
            *a.offset(i as isize) as f64,
            *a.offset(ii as isize) as f64,
            frac(x),
        ),
        interpolate(
            *b.offset(i as isize) as f64,
            *b.offset(ii as isize) as f64,
            frac(x),
        ),
        frac(y),
    ) / 255.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn material_pixels(
    map: *mut MaterialMap,
    p: *mut Json,
    pixels: i32,
    linework: bool,
) -> bool {
    if (*map).prepared {
        return ((*map).pixels != (null_mut::<c_void>() as *mut u32));
    }
    (*map).prepared = true;
    let def: *mut Json = (*map).def;
    let key: *mut i8 = text(def, c"texture".as_ptr().cast_mut());
    if def.is_null() || pixels < 1 || pixels > 2048 {
        return false;
    }
    if !linework && strncmp(key, c"asset:".as_ptr().cast_mut(), 6usize) == 0 {
        let mut image0: *mut Json =
            find_id(get(p, c"textures".as_ptr().cast_mut()), key.offset(6isize));
        if image0.is_null()
            && (is(p, c"id".as_ptr().cast_mut(), key.offset(6isize)) as i32) != 0
            && !get(p, c"dataUrl".as_ptr().cast_mut()).is_null()
        {
            image0 = p;
        }
        if !decode_picture(
            image0,
            pixels,
            &raw mut (*map).pixels,
            &raw mut (*map).width,
            &raw mut (*map).height,
        ) {
            return false;
        }
        {
            let mut i: i32 = 0;
            while i < (*map).width * (*map).height {
                {
                    let c: u32 = *(*map).pixels.offset(i as isize);
                    (*(*map).pixels.offset(i as isize)) =
                        (c & 4278190080u32) | rgb_times(c, (*map).tint);
                }
                i += 1;
            }
        }
        return true;
    }
    if !linework && (generate_texture(map, pixels) as i32) != 0 {
        return true;
    }
    let mut g: Generator = zeroed::<Generator>();
    let mut pat: Pattern = zeroed::<Pattern>();
    let mut info: *mut Json = null_mut::<Json>();
    let mut weight: f64 = 0.0f64;
    let mut ink: u32 = 0u32;
    if linework {
        info = material_pattern(def);
        if is(
            info,
            c"type".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
            drop(info);
            return false;
        }
        pat = pattern_info(info);
        (*map).tile = pat.tile;
        (*map).angle = (num(info, c"angle".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64;
        (*map).offset = v(
            component(info, c"offset".as_ptr().cast_mut(), 0, 0.0f64),
            component(info, c"offset".as_ptr().cast_mut(), 1, 0.0f64),
        );
        weight = number(info, c"lineWeight".as_ptr().cast_mut(), 1.0f64) * 0.075f64;
        ink = color(text(info, c"lineColor".as_ptr().cast_mut()), 0u32);
    } else if !generator_init(def, &raw mut g) {
        return false;
    }
    (*map).width = {
        let value = pixels;
        (*map).height = value;
        value
    };
    (*map).pixels = (resize(
        null_mut::<c_void>(),
        (size_of::<u32>() * (pixels as usize) * ((pixels as u64) as usize)),
    ) as *mut u32);
    {
        let mut y: i32 = 0;
        while y < pixels {
            {
                let mut x: i32 = 0;
                'cycle3: while x < pixels {
                    {
                        let u: f64 = ((x as f64) + 0.5f64) / (pixels as f64);
                        let t: f64 = ((y as f64) + 0.5f64) / (pixels as f64);
                        let mut c: u32 = 0;
                        if linework {
                            let d: f64 = line_distance(pat, v(u * pat.tile.x, t * pat.tile.y));
                            let px: f64 = fmax(pat.tile.x, pat.tile.y) / (pixels as f64);
                            c = mix_rgba((*map).color, ink, 0.5f64 + (weight - d) / px);
                        } else if g.kind == ARTWORK {
                            c = art_pixel(&raw mut g, u * 512.0f64, t * 512.0f64);
                        } else if g.kind == AREA_RUG {
                            c = scale_color(
                                rug_pixel(&raw mut g, u * 512.0f64, t * 512.0f64),
                                1.0f64 + (hash3(x, y, 13u32) - 0.5f64) * 0.12f64,
                            );
                        } else if g.kind == WIRE_MESH {
                            let d: f64 = fmin(
                                distance_to_line(u - t, 0.5f64),
                                distance_to_line(u + t, 0.5f64),
                            );
                            let alpha: u32 = clamp(
                                255.0f64 * (0.5f64 + (0.0276f64 - d) * (pixels as f64)),
                                0.0f64,
                                255.0f64,
                            ) as u32;
                            (*(*map).pixels.offset((y * pixels + x) as isize)) =
                                (alpha << 24) | rgb_times((*map).color, 15462124u32);
                            {
                                x += 1;
                                continue 'cycle3;
                            }
                        } else {
                            (*(*map).pixels.offset((y * pixels + x) as isize)) =
                                flame_pixel(&raw mut g, u, t);
                            {
                                x += 1;
                                continue 'cycle3;
                            }
                        }
                        if !linework {
                            c = rgb_times(
                                c,
                                if (*text(def, c"tint".as_ptr().cast_mut()) as i32) != 0 {
                                    (*map).tint
                                } else {
                                    g.base
                                },
                            );
                        }
                        (*(*map).pixels.offset((y * pixels + x) as isize)) = c | 4278190080u32;
                    }
                    x += 1;
                }
            }
            y += 1;
        }
    }
    drop(info);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn prepare_map(
    book: *mut MaterialBook,
    index: i32,
    p: *mut Json,
    mut pixels: i32,
    linework: bool,
) -> bool {
    if index < 0 || index >= (*book).n {
        return false;
    }
    let m: *mut MaterialMap = (*book).maps.offset(index as isize);
    if (*m).prepared {
        return ((*m).pixels != (null_mut::<c_void>() as *mut u32));
    }
    let limit: usize = (64u32 * 1024u32 * 1024u32) as usize;
    while (pixels >= 32
        && (*book).bytes
            + (size_of::<u32>() + 1usize) * (pixels as usize) * ((pixels as u64) as usize)
            > limit)
    {
        pixels /= 2;
    }
    if pixels < 32 {
        (*m).prepared = true;
        (*book).limited = true;
        return false;
    }
    if !material_pixels(m, p, pixels, linework) {
        return false;
    }
    (*book).bytes += ((size_of::<u32>() + ((if !(*m).relief.is_null() { 1 } else { 0 }) as usize))
        * ((*m).width as usize)
        * (((*m).height as u64) as usize));
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Studio {
    pub map: *mut MaterialMap,
    pub right: V3,
    pub up: V3,
    pub eye: V3,
    pub w: i32,
    pub h: i32,
    pub center: V,
    pub scale: f64,
    pub sa: f64,
    pub ca: f64,
    pub contrast: f64,
    pub pixels: *mut u32,
    pub depth: *mut f32,
    pub vector: bool,
    pub mono: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SwatchVertex {
    pub point: V,
    pub uv: V,
    pub n: V3,
    pub depth: f64,
}
unsafe fn sample_uv(s: *mut Studio, mut pos: V) -> V {
    let m: *mut MaterialMap = (*s).map;
    pos = sub(pos, (*m).offset);
    return v(
        (pos.x * (*s).ca + pos.y * (*s).sa) / (*m).tile.x,
        (pos.x * (*s).sa - pos.y * (*s).ca) / (*m).tile.y,
    );
}

unsafe fn luminance(c: u32) -> f64 {
    return (0.2126f64 * (((c >> 16) & 255u32) as f64)
        + 0.7152f64 * (((c >> 8) & 255u32) as f64)
        + 0.0722f64 * ((c & 255u32) as f64))
        / 255.0f64;
}

unsafe fn sample_light(s: *mut Studio, uv: V, mut n: V3, bg: u32, flat: bool) -> u32 {
    let m: *mut MaterialMap = (*s).map;
    let tex: u32 = texture_color(m, uv);
    let mut base: u32 = tex & 16777215u32;
    let mut alpha: f64 = if (flat as i32) != 0 || ((*s).vector as i32) != 0 {
        1.0f64
    } else {
        (*m).opacity
    };
    if !(*s).vector {
        alpha *= ((tex >> 24) as f64) / 255.0f64;
    }
    if !flat {
        if !(*s).vector && !(*m).pixels.is_null() && (*m).bump > 0.0f64 {
            let h: f64 = texture_height(m, uv);
            let dx: f64 = texture_height(m, add(uv, v(1.0f64 / ((*m).width as f64), 0.0f64))) - h;
            let dy: f64 = texture_height(m, add(uv, v(0.0f64, 1.0f64 / ((*m).height as f64)))) - h;
            n = normalized(plus(
                n,
                times(
                    V3 {
                        x: -dx,
                        y: dy,
                        z: 0.0f64,
                    },
                    (*m).bump * 2.0f64,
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
        if (*s).vector {
            base = scale_color(base, 1.0f64 - 0.7f64 * (*s).contrast * (1.0f64 - d));
        } else {
            let lens: f64 = 1.0f64 - clamp(n.z, 0.0f64, 1.0f64);
            let f: f64 = pow(lens, 5.0f64);
            let gloss: f64 = 1.0f64 - (*m).rough;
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
            let light: f64 =
                (0.44f64 + 0.54f64 * d + 0.08f64 * n.y) * (1.0f64 - (*m).metal * 0.56f64);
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
                (0.06f64 + 0.63f64 * gloss + 0.31f64 * (*m).metal) * highlight + 0.34f64 * f;
            let sheen: f64 = gloss * (0.05f64 + 0.32f64 * (*m).metal);
            base = scale_color(base, light + (*m).metal * env * 0.68f64);
            base = mix_rgba(base, scale_color(15200511u32, env), sheen);
            base = mix_rgba(base, 16777215u32, spec);
            if (*m).glow > 0.0f64 {
                base = mix_rgba(base, (*m).light, 1.0f64 - exp(-(*m).glow));
            }
            alpha *= 1.0f64 - clamp((*m).transmission, 0.0f64, 1.0f64) * 0.64f64;
            alpha += f * (1.0f64 - alpha);
        }
    }
    if (*s).mono {
        base = scale_color(16777215u32, luminance(base));
    }
    return mix_rgba(bg, base, alpha) & 16777215u32;
}

unsafe fn studio_vertex(s: *mut Studio, pos: V3, normal: V3, uv: V) -> SwatchVertex {
    let xy0: V = v(dot3(pos, (*s).right), -dot3(pos, (*s).up));
    let sn: V3 = V3 {
        x: dot3(normal, (*s).right),
        y: dot3(normal, (*s).up),
        z: dot3(normal, (*s).eye),
    };
    return SwatchVertex {
        point: add((*s).center, mul(xy0, (*s).scale)),
        uv: sample_uv(s, uv),
        n: sn,
        depth: dot3(pos, (*s).eye),
    };
}

unsafe fn studio_bg(s: *mut Studio, x: i32, y: i32) -> u32 {
    let bg: u32 = (if (ui_palette.dark as i32) != 0 {
        (if ((*s).vector as i32) != 0 {
            4868684
        } else {
            3552825
        })
    } else {
        (if ((*s).vector as i32) != 0 {
            16777215
        } else {
            15395045
        })
    }) as u32;
    return scale_color(
        bg,
        (1.03f64 - (0.08f64 * (y as f64)) / ((*s).h as f64))
            + (0.02f64 * (x as f64)) / ((*s).w as f64),
    );
}

unsafe fn swatch_triangle(s: *mut Studio, a: SwatchVertex, b: SwatchVertex, c: SwatchVertex) {
    let ab: V = sub(b.point, a.point);
    let ac: V = sub(c.point, a.point);
    let den: f64 = cross(ab, ac);
    if fabs(den) < 1e-10f64 {
        return;
    }
    let x0: i32 = fmax(0.0f64, floor(fmin(a.point.x, fmin(b.point.x, c.point.x)))) as i32;
    let x1: i32 = fmin(
        ((*s).w - 1) as f64,
        ceil(fmax(a.point.x, fmax(b.point.x, c.point.x))),
    ) as i32;
    let y0: i32 = fmax(0.0f64, floor(fmin(a.point.y, fmin(b.point.y, c.point.y)))) as i32;
    let y1: i32 = fmin(
        ((*s).h - 1) as f64,
        ceil(fmax(a.point.y, fmax(b.point.y, c.point.y))),
    ) as i32;
    {
        let mut j: i32 = y0;
        while j <= y1 {
            {
                let mut i: i32 = x0;
                'cycle2: while i <= x1 {
                    {
                        let q: V = sub(v((i as f64) + 0.5f64, (j as f64) + 0.5f64), a.point);
                        let t: f64 = cross(q, ac) / den;
                        let u: f64 = cross(ab, q) / den;
                        let w: f64 = 1.0f64 - t - u;
                        if t < (-1e-08f64) || u < (-1e-08f64) || w < (-1e-08f64) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let k: i32 = j * (*s).w + i;
                        let z: f64 = a.depth * w + b.depth * t + c.depth * u;
                        if (z <= (*(*s).depth.offset(k as isize) as f64)) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        (*(*s).depth.offset(k as isize)) = z as f32;
                        let uv: V = add(mul(a.uv, w), add(mul(b.uv, t), mul(c.uv, u)));
                        let mut n: V3 =
                            normalized(plus(times(a.n, w), plus(times(b.n, t), times(c.n, u))));
                        if n.z < 0.0f64 {
                            n = times(n, -1i32 as f64);
                        }
                        (*(*s).pixels.offset(k as isize)) =
                            sample_light(s, uv, n, studio_bg(s, i, j), false);
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

unsafe fn sample_face(s: *mut Studio, normal: V3, length0: f64, d: f64) {
    let center: V3 = times(normal, d);
    let u: V3 = if fabs(normal.y) > 0.9f64 {
        V3 {
            x: 1.0f64,
            y: 0.0f64,
            z: 0.0f64,
        }
    } else {
        V3 {
            x: normal.z,
            y: 0.0f64,
            z: -normal.x,
        }
    };
    let up: V3 = normal3(normal, u);
    let mut verts: [SwatchVertex; 4] = [zeroed::<SwatchVertex>(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let x: f64 = (if (i & 1) != 0 { 0.5f64 } else { (-0.5f64) }) * length0;
                let y: f64 = (if (i & 2) != 0 { 0.5f64 } else { (-0.5f64) }) * length0;
                (*(&raw mut verts as *mut SwatchVertex).offset(i as isize)) = studio_vertex(
                    s,
                    plus(center, plus(times(u, x), times(up, y))),
                    normal,
                    v(x, y),
                );
            }
            i += 1;
        }
    }
    swatch_triangle(
        s,
        *(&raw mut verts as *mut SwatchVertex).offset(0isize),
        *(&raw mut verts as *mut SwatchVertex).offset(1isize),
        *(&raw mut verts as *mut SwatchVertex).offset(2isize),
    );
    swatch_triangle(
        s,
        *(&raw mut verts as *mut SwatchVertex).offset(2isize),
        *(&raw mut verts as *mut SwatchVertex).offset(1isize),
        *(&raw mut verts as *mut SwatchVertex).offset(3isize),
    );
}

// A curved profile revolved about the vertical axis forms the pot, lid and sphere.
// The spout and handle follow curved centre lines with a changing tube radius.

unsafe fn studio_row(
    s: *mut Studio,
    prev: *mut SwatchVertex,
    start: bool,
    center: V3,
    tangent: V,
    normal: V,
    radius: f64,
    length0: f64,
    h: f64,
    tube: bool,
) {
    let mut cur: [SwatchVertex; 81] = [zeroed::<SwatchVertex>(); 81];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[SwatchVertex; 81]>() / size_of::<SwatchVertex>()) as i32)) {
            {
                let u: f64 = ((i as f64)
                    / ((((size_of::<[SwatchVertex; 81]>() / size_of::<SwatchVertex>()) as i32)
                        as f64)
                        - 1.0f64));
                let t: f64 = (u - 0.5f64) * 3.141592653589793f64 * 2.0f64;
                let axis: V3 = if (tube as i32) != 0 {
                    V3 {
                        x: -tangent.y,
                        y: tangent.x,
                        z: 0.0f64,
                    }
                } else {
                    V3 {
                        x: 1.0f64,
                        y: 0.0f64,
                        z: 0.0f64,
                    }
                };
                let outward: V3 = plus(
                    times(axis, sin(t)),
                    V3 {
                        x: 0.0f64,
                        y: 0.0f64,
                        z: cos(t),
                    },
                );
                let n: V3 = if (tube as i32) != 0 {
                    outward
                } else {
                    plus(
                        times(outward, normal.x),
                        V3 {
                            x: 0.0f64,
                            y: normal.y,
                            z: 0.0f64,
                        },
                    )
                };
                (*(&raw mut cur as *mut SwatchVertex).offset(i as isize)) = studio_vertex(
                    s,
                    plus(center, times(outward, radius)),
                    n,
                    v((u - 0.5f64) * length0, h),
                );
                if i != 0 && !start {
                    swatch_triangle(
                        s,
                        *prev.offset((i - 1) as isize),
                        *prev.offset(i as isize),
                        *(&raw mut cur as *mut SwatchVertex).offset((i - 1) as isize),
                    );
                    swatch_triangle(
                        s,
                        *(&raw mut cur as *mut SwatchVertex).offset((i - 1) as isize),
                        *prev.offset(i as isize),
                        *(&raw mut cur as *mut SwatchVertex).offset(i as isize),
                    );
                }
            }
            i += 1;
        }
    }
    memcpy(
        prev as *mut c_void,
        (&raw mut cur as *mut SwatchVertex) as *mut c_void,
        size_of::<[SwatchVertex; 81]>(),
    );
}

unsafe fn sample_sphere(s: *mut Studio) {
    let mut row: [SwatchVertex; 81] = [zeroed::<SwatchVertex>(); 81];
    {
        let mut j: i32 = 0;
        while j <= 40 {
            {
                let t: f64 = ((j as f64) / 40.0f64 - 0.5f64) * 3.141592653589793f64;
                studio_row(
                    s,
                    &raw mut row as *mut SwatchVertex,
                    j == 0,
                    V3 {
                        x: 0.0f64,
                        y: 15.0f64 * sin(t),
                        z: 0.0f64,
                    },
                    v(0.0f64, 0.0f64),
                    v(cos(t), sin(t)),
                    15.0f64 * cos(t),
                    3.141592653589793f64 * 30.0f64,
                    15.0f64 * t,
                    false,
                );
            }
            j += 1;
        }
    }
}

unsafe fn profile_point(path: *mut V3, n: i32, u: f64) -> V3 {
    let i: i32 = clamp(floor(u), 0.0f64, (n - 2) as f64) as i32;
    let a: V3 = *path.offset((if i != 0 { (i - 1) } else { 0 }) as isize);
    let b: V3 = *path.offset(i as isize);
    let c: V3 = *path.offset((i + 1) as isize);
    let d: V3 = (*path.offset((if i + 2 < n { (i + 2) } else { (n - 1) }) as isize));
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

unsafe fn sample_curve(s: *mut Studio, path: *mut V3, n: i32, tube: bool) {
    let mut row: [SwatchVertex; 81] = [zeroed::<SwatchVertex>(); 81];
    let mut length0: f64 = 0.0f64;
    let mut prev: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i <= (n - 1) * 5 {
            {
                let f: f64 = (i as f64) * 0.2f64;
                let a: V3 = profile_point(path, n, f - 0.01f64);
                let b: V3 = profile_point(path, n, f);
                let c: V3 = profile_point(path, n, f + 0.01f64);
                let dir: V = unit(v(c.x - a.x, c.y - a.y));
                let pos: V = v(b.x, b.y);
                if i != 0 {
                    length0 += dist(prev, pos);
                }
                prev = pos;
                studio_row(
                    s,
                    &raw mut row as *mut SwatchVertex,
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
            i += 1;
        }
    }
}

unsafe fn sample_teapot(s: *mut Studio) {
    static mut body: [V3; 13] = unsafe {
        [
            V3 {
                x: 0.0f64,
                y: -7i32 as f64,
                ..zeroed()
            },
            V3 {
                x: 6.4f64,
                y: -7i32 as f64,
                ..zeroed()
            },
            V3 {
                x: 7.2f64,
                y: -6.7f64,
                ..zeroed()
            },
            V3 {
                x: 7.15f64,
                y: -6.3f64,
                ..zeroed()
            },
            V3 {
                x: 8.6f64,
                y: -5.3f64,
                ..zeroed()
            },
            V3 {
                x: 9.8f64,
                y: -3.8f64,
                ..zeroed()
            },
            V3 {
                x: 10.0f64,
                y: -1.5f64,
                ..zeroed()
            },
            V3 {
                x: 9.1f64,
                y: 1.9f64,
                ..zeroed()
            },
            V3 {
                x: 7.9f64,
                y: 4.6f64,
                ..zeroed()
            },
            V3 {
                x: 7.9f64,
                y: 5.35f64,
                ..zeroed()
            },
            V3 {
                x: 7.3f64,
                y: 5.55f64,
                ..zeroed()
            },
            V3 {
                x: 7.0f64,
                y: 5.4f64,
                ..zeroed()
            },
            V3 {
                x: 6.95f64,
                y: 5.05f64,
                ..zeroed()
            },
        ]
    };
    static mut top: [V3; 10] = unsafe {
        [
            V3 {
                x: 0.0f64,
                y: 5.0f64,
                ..zeroed()
            },
            V3 {
                x: 6.85f64,
                y: 5.2f64,
                ..zeroed()
            },
            V3 {
                x: 6.9f64,
                y: 5.58f64,
                ..zeroed()
            },
            V3 {
                x: 6.6f64,
                y: 5.82f64,
                ..zeroed()
            },
            V3 {
                x: 3.3f64,
                y: 6.7f64,
                ..zeroed()
            },
            V3 {
                x: 1.0f64,
                y: 7.3f64,
                ..zeroed()
            },
            V3 {
                x: 1.5f64,
                y: 8.3f64,
                ..zeroed()
            },
            V3 {
                x: 1.75f64,
                y: 8.9f64,
                ..zeroed()
            },
            V3 {
                x: 1.29f64,
                y: 9.5f64,
                ..zeroed()
            },
            V3 {
                x: 0.0f64,
                y: 9.8f64,
                ..zeroed()
            },
        ]
    };
    static mut grip: [V3; 7] = unsafe {
        [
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
        ]
    };
    static mut spout: [V3; 9] = unsafe {
        [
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
        ]
    };
    sample_curve(
        s,
        &raw mut body as *mut V3,
        ((size_of::<[V3; 13]>() / size_of::<V3>()) as i32),
        false,
    );
    sample_curve(
        s,
        &raw mut top as *mut V3,
        ((size_of::<[V3; 10]>() / size_of::<V3>()) as i32),
        false,
    );
    sample_curve(
        s,
        &raw mut grip as *mut V3,
        ((size_of::<[V3; 7]>() / size_of::<V3>()) as i32),
        true,
    );
    sample_curve(
        s,
        &raw mut spout as *mut V3,
        ((size_of::<[V3; 9]>() / size_of::<V3>()) as i32),
        true,
    );
}

#[no_mangle]
pub unsafe extern "C" fn sample_preview(
    p: *mut SpecPreview,
    dc: *mut c_void,
    r: tagRECT,
    map: *mut MaterialMap,
    image0: *mut Json,
) -> bool {
    let w: i32 = r.right - r.left;
    let h: i32 = r.bottom - r.top;
    if dc.is_null()
        || (*map).def.is_null()
        || w < 1
        || h < 1
        || w > 4096
        || h > 4096
        || w * h > 4194304
    {
        return false;
    }
    let flat: bool = (*p).technique >= 4;
    let vector: bool = (*p).technique == 5 || (!flat && ((*p).weights as i32) != 0);
    let key: *mut i8 = text((*map).def, c"texture".as_ptr().cast_mut());
    let mut source: *mut Json = plan();
    if strncmp(key, c"asset:".as_ptr().cast_mut(), 6usize) == 0 {
        if !image0.is_null()
            && (is(image0, c"id".as_ptr().cast_mut(), key.offset(6isize)) as i32) != 0
        {
            source = image0;
        } else if find_id(
            get(source, c"textures".as_ptr().cast_mut()),
            key.offset(6isize),
        )
        .is_null()
        {
            source = app.catalog;
        }
    }
    material_pixels(map, source, 256, vector);
    let cy: f64 = cos((*p).yaw);
    let sy: f64 = sin((*p).yaw);
    let ct: f64 = cos((*p).pitch);
    let st: f64 = sin((*p).pitch);
    let mut span: [f64; 6] = [36.0f64, 35.0f64, 45.0f64, 62.0f64, 48.0f64, 48.0f64];
    let shape: i32 = (clamp(
        (*p).technique as f64,
        0.0f64,
        ((((size_of::<[f64; 6]>() / size_of::<f64>()) as i32) - 1) as f64),
    ) as i32);
    let mut s: Studio = Studio {
        map: map,
        right: V3 {
            x: cy,
            y: 0.0f64,
            z: -sy,
        },
        eye: V3 {
            x: sy * ct,
            y: st,
            z: cy * ct,
        },
        w: w,
        h: h,
        center: add(v((w as f64) * 0.5f64, (h as f64) * 0.5f64), (*p).pan),
        scale: (fmin(w as f64, h as f64) / (*(&raw mut span as *mut f64).offset(shape as isize)))
            * clamp((*p).scale, 0.1f64, 30.0f64),
        sa: sin((*map).angle),
        ca: cos((*map).angle),
        vector: vector,
        mono: (*p).monochrome,
        ..zeroed()
    };
    s.up = normal3(s.eye, s.right);
    if vector {
        let pattern: *mut Json = material_pattern((*map).def);
        s.contrast = clamp(
            number(pattern, c"shading".as_ptr().cast_mut(), 50.0f64) / 100.0f64,
            0.0f64,
            1.0f64,
        );
        drop(pattern);
    }
    let n: usize = (w as usize) * (h as usize);
    s.pixels = (resize(null_mut::<c_void>(), n * size_of::<u32>()) as *mut u32);
    if flat {
        {
            let mut j: i32 = 0;
            while j < h {
                {
                    let mut i: i32 = 0;
                    while i < w {
                        {
                            let uv: V = sample_uv(
                                &raw mut s,
                                v(
                                    (((i as f64) + 0.5f64) - s.center.x) / s.scale,
                                    (s.center.y - (j as f64) - 0.5f64) / s.scale,
                                ),
                            );
                            (*s.pixels.offset((j * w + i) as isize)) = sample_light(
                                &raw mut s,
                                uv,
                                V3 {
                                    x: 0.0f64,
                                    y: 0.0f64,
                                    z: 1.0f64,
                                },
                                (if ((i / 10 + j / 10) & 1) != 0 {
                                    15658734
                                } else {
                                    13421772
                                }) as u32,
                                true,
                            );
                        }
                        i += 1;
                    }
                }
                j += 1;
            }
        }
    } else {
        s.depth = (resize(null_mut::<c_void>(), n * size_of::<f32>()) as *mut f32);
        let base: f64 = (if shape == 0 {
            7
        } else {
            (if shape == 1 {
                15
            } else {
                (if shape == 2 { 12 } else { 0 })
            })
        }) as f64;
        {
            let mut j: i32 = 0;
            while j < h {
                {
                    let mut i: i32 = 0;
                    while i < w {
                        {
                            let x: f64 = ((i as f64) - s.center.x) / s.scale;
                            let y: f64 = ((j as f64) - s.center.y) / s.scale - base * ct;
                            let d: f64 = ((x - 1.5f64) * (x - 1.5f64)) / 120.0f64
                                + (y * y) / (4.0f64 + 48.0f64 * st * st);
                            (*s.depth.offset((j * w + i) as isize)) = -(1e+300f64 as f32);
                            (*s.pixels.offset((j * w + i) as isize)) = scale_color(
                                studio_bg(&raw mut s, i, j),
                                if (vector as i32) != 0 || base == 0.0 {
                                    1.0f64
                                } else {
                                    (1.0f64 - 0.33f64 * exp(-d))
                                },
                            );
                        }
                        i += 1;
                    }
                }
                j += 1;
            }
        }
        if shape == 0 {
            sample_teapot(&raw mut s);
        } else if shape == 1 {
            sample_sphere(&raw mut s);
        } else if shape == 2 {
            let mut normals: [V3; 6] = [
                V3 {
                    x: 1.0f64,
                    y: 0.0f64,
                    z: 0.0f64,
                },
                V3 {
                    x: -1i32 as f64,
                    y: 0.0f64,
                    z: 0.0f64,
                },
                V3 {
                    x: 0.0f64,
                    y: 1.0f64,
                    z: 0.0f64,
                },
                V3 {
                    x: 0.0f64,
                    y: -1i32 as f64,
                    z: 0.0f64,
                },
                V3 {
                    x: 0.0f64,
                    y: 0.0f64,
                    z: 1.0f64,
                },
                V3 {
                    x: 0.0f64,
                    y: 0.0f64,
                    z: -1i32 as f64,
                },
            ];
            {
                let mut k: i32 = 0;
                while (k < ((size_of::<[V3; 6]>() / size_of::<V3>()) as i32)) {
                    if dot3(s.eye, *(&raw mut normals as *mut V3).offset(k as isize)) > 0.0f64 {
                        sample_face(
                            &raw mut s,
                            *(&raw mut normals as *mut V3).offset(k as isize),
                            24.0f64,
                            12.0f64,
                        );
                    }
                    k += 1;
                }
            }
        } else {
            sample_face(
                &raw mut s,
                V3 {
                    x: 0.0f64,
                    y: 1.0f64,
                    z: 0.0f64,
                },
                42.0f64,
                0.0f64,
            );
        }
        if vector {
            {
                let mut j: i32 = 1;
                while j < h - 1 {
                    {
                        let mut i: i32 = 1;
                        'cycle7: while i < w - 1 {
                            {
                                let t: i32 = j * w + i;
                                if !(fpclassify(
                                    2,
                                    1,
                                    -1i32,
                                    -2i32,
                                    0,
                                    *s.depth.offset(t as isize) as f64,
                                ) <= 0)
                                {
                                    {
                                        i += 1;
                                        continue 'cycle7;
                                    }
                                }
                                if (!(fpclassify(
                                    2,
                                    1,
                                    -1i32,
                                    -2i32,
                                    0,
                                    *s.depth.offset((t + 1) as isize) as f64,
                                ) <= 0)
                                    || !(fpclassify(
                                        2,
                                        1,
                                        -1i32,
                                        -2i32,
                                        0,
                                        *s.depth.offset((t - 1) as isize) as f64,
                                    ) <= 0)
                                    || !(fpclassify(
                                        2,
                                        1,
                                        -1i32,
                                        -2i32,
                                        0,
                                        *s.depth.offset((t - w) as isize) as f64,
                                    ) <= 0)
                                    || !(fpclassify(
                                        2,
                                        1,
                                        -1i32,
                                        -2i32,
                                        0,
                                        *s.depth.offset((t + w) as isize) as f64,
                                    ) <= 0))
                                {
                                    (*s.pixels.offset(t as isize)) = 2236962u32;
                                }
                            }
                            i += 1;
                        }
                    }
                    j += 1;
                }
            }
        }
        free(s.depth as *mut c_void);
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: w,
            biHeight: -h,
            biPlanes: 1u16,
            biBitCount: 32u16,
            biCompression: 0u32,
            ..zeroed()
        },
        ..zeroed()
    };
    let done: i32 = SetDIBitsToDevice(
        dc,
        r.left,
        r.top,
        w as u32,
        h as u32,
        0,
        0,
        0u32,
        h as u32,
        s.pixels as *mut c_void,
        &raw mut bi,
        0u32,
    );
    free(s.pixels as *mut c_void);
    return done > 0;
}

#[no_mangle]
pub unsafe extern "C" fn encode_pixels(
    f: *mut c_void,
    pixels: *mut u8,
    width: i32,
    height: i32,
    options: *mut Json,
) -> bool {
    if (f.is_null()
        || pixels.is_null()
        || width < 1
        || height < 1
        || width > 16384
        || height > 16384
        || (width as usize) * (height as usize) > 64000000usize)
    {
        return false;
    }
    if is(
        options,
        c"format".as_ptr().cast_mut(),
        c"webp".as_ptr().cast_mut(),
    ) {
        return write_webp(
            f,
            pixels,
            width,
            height,
            clamp(
                number(options, c"quality".as_ptr().cast_mut(), 92.0f64),
                10.0f64,
                100.0f64,
            ) as i32,
        );
    }
    if (*text(options, c"format".as_ptr().cast_mut()) as i32) != 0
        && !is(
            options,
            c"format".as_ptr().cast_mut(),
            c"jpg".as_ptr().cast_mut(),
        )
        && !is(
            options,
            c"format".as_ptr().cast_mut(),
            c"png".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    let mut factory: *mut IWICImagingFactory = null_mut::<IWICImagingFactory>();
    let mut ok: bool = false;
    if (CoCreateInstance(
        &raw mut CLSID_WICImagingFactory2,
        null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut IID_IWICImagingFactory,
        &raw mut factory as *mut *mut c_void,
    ) >= 0)
    {
        let stream: *mut IStream = image_stream(
            factory,
            pixels,
            width as u32,
            height as u32,
            flag(options, c"alpha".as_ptr().cast_mut()),
            options,
        );
        if !stream.is_null() {
            let mut memory: *mut c_void = null_mut::<c_void>();
            let mut stat: tagSTATSTG = zeroed::<tagSTATSTG>();
            if (transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut IStream, *mut tagSTATSTG, u32) -> i32,
            >((*(*stream).lpVtbl).Stat)(
                stream, &raw mut stat, STATFLAG_NONAME as u32
            ) >= 0
                && GetHGlobalFromStream(stream, &raw mut memory) >= 0)
            {
                let data: *mut u8 = GlobalLock(memory) as *mut u8;
                if !data.is_null() {
                    let len: usize = stat.cbSize.QuadPart as usize;
                    ok = fwrite(data as *mut c_void, 1usize, len, f) == len;
                    GlobalUnlock(memory);
                }
            }
            transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>(
                (*(*stream).lpVtbl).Release,
            )(stream);
        }
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*factory).lpVtbl).Release,
        )(factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    return ok;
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

#[repr(C)]
#[derive(Copy, Clone)]
struct HdrInput {
    pub p: *mut u8,
    pub end: *mut u8,
}
unsafe fn hdr_line(in_: *mut HdrInput, line: *mut i8) -> bool {
    let end: *mut u8 = memchr(
        (*in_).p as *mut c_void,
        10,
        (*in_).end.offset_from((*in_).p) as usize,
    ) as *mut u8;
    if end.is_null() || end.offset_from((*in_).p) >= 1024isize {
        return false;
    }
    let mut len: usize = end.offset_from((*in_).p) as usize;
    if len != 0 && (*(*in_).p.offset((len - 1usize) as isize) as i32) == 13 {
        len -= 1;
    }
    if !memchr((*in_).p as *mut c_void, 0, len).is_null() {
        return false;
    }
    memcpy(line as *mut c_void, (*in_).p as *mut c_void, len);
    (*line.offset(len as isize)) = 0 as i8;
    (*in_).p = end.offset(1isize);
    return true;
}

unsafe fn hdr_row(in_: *mut HdrInput, row: *mut u8, count0: i32) -> bool {
    if (*in_).end.offset_from((*in_).p) < 4isize {
        return false;
    }
    let h: *mut u8 = (*in_).p;
    if (count0 >= 8
        && (*h.offset(0isize) as i32) == 2
        && (*h.offset(1isize) as i32) == 2
        && (*h.offset(2isize) as i32) < 128)
    {
        if ((((*h.offset(2isize) as i32) << 8) | (*h.offset(3isize) as i32)) != count0) {
            return false;
        }
        {
            let place = &raw mut (*in_).p;
            *place = (*place).offset(4isize);
            *place
        };
        {
            let mut ch: i32 = 0;
            while ch < 4 {
                {
                    let mut col: i32 = 0;
                    while col < count0 {
                        if (*in_).p == (*in_).end {
                            return false;
                        }
                        let mut run: i32 = *{
                            let place = &raw mut (*in_).p;
                            let old = *place;
                            *place = (*place).add(1);
                            old
                        } as i32;
                        let same: bool = run > 128;
                        if same {
                            run -= 128;
                        }
                        if (run == 0
                            || run > count0 - col
                            || (*in_).end.offset_from((*in_).p)
                                < ((if (same as i32) != 0 { 1 } else { run }) as isize))
                        {
                            return false;
                        }
                        {
                            let mut i: i32 = 0;
                            while i < run {
                                (*row.offset(((col + i) * 4 + ch) as isize)) = *(*in_)
                                    .p
                                    .offset((if (same as i32) != 0 { 0 } else { i }) as isize);
                                i += 1;
                            }
                        }
                        {
                            let place = &raw mut (*in_).p;
                            *place = (*place)
                                .offset((if (same as i32) != 0 { 1 } else { run }) as isize);
                            *place
                        };
                        col += run;
                    }
                }
                ch += 1;
            }
        }
    } else {
        let mut shift: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count0 {
                let p: *mut u8 = (*in_).p;
                if (*in_).end.offset_from(p) < 4isize {
                    return false;
                }
                {
                    let place = &raw mut (*in_).p;
                    *place = (*place).offset(4isize);
                    *place
                };
                if (*p.offset(0isize) as i32) == 1
                    && (*p.offset(1isize) as i32) == 1
                    && (*p.offset(2isize) as i32) == 1
                {
                    if i == 0 || shift > 16 {
                        return false;
                    }
                    let run: i32 = ((*p.offset(3isize) as i32) << shift);
                    if run > count0 - i {
                        return false;
                    }
                    {
                        let mut k: i32 = 0;
                        while k < run {
                            memcpy(
                                row.offset((4 * (i + k)) as isize) as *mut c_void,
                                row.offset((4 * (i - 1)) as isize) as *mut c_void,
                                4usize,
                            );
                            k += 1;
                        }
                    }
                    i += run;
                    shift += 8;
                } else {
                    memcpy(
                        row.offset(
                            (4 * {
                                let place = &raw mut i;
                                let old = *place;
                                *place += 1;
                                old
                            }) as isize,
                        ) as *mut c_void,
                        p as *mut c_void,
                        4usize,
                    );
                    shift = 0;
                }
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn read_hdr(
    data: *mut u8,
    length0: usize,
    pixels: *mut *mut u32,
    width: *mut i32,
    height: *mut i32,
) -> bool {
    (*pixels) = null_mut::<u32>();
    (*width) = {
        let value = 0;
        (*height) = value;
        value
    };
    if (data.is_null() || length0 < 16usize || length0 > ((12u32 * 1024u32 * 1024u32) as usize)) {
        return false;
    }
    let mut in_: HdrInput = HdrInput {
        p: data,
        end: data.offset(length0 as isize),
    };
    let mut line: [i8; 1024] = [0; 1024];
    if !hdr_line(&raw mut in_, &raw mut line as *mut i8)
        || (!(strcmp(&raw mut line as *mut i8, c"#?RADIANCE".as_ptr().cast_mut()) == 0)
            && !(strcmp(&raw mut line as *mut i8, c"#?RGBE".as_ptr().cast_mut()) == 0))
    {
        return false;
    }
    let mut found: bool = false;
    'cycle1: loop {
        if in_.p.offset_from(data) > 65536isize || !hdr_line(&raw mut in_, &raw mut line as *mut i8)
        {
            return false;
        }
        if (*(&raw mut line as *mut i8)) == 0 {
            break 'cycle1;
        }
        if strcmp(
            &raw mut line as *mut i8,
            c"FORMAT=32-bit_rle_rgbe".as_ptr().cast_mut(),
        ) == 0
        {
            found = true;
        }
    }
    let mut sign1: i8 = 0;
    let mut sign2: i8 = 0;
    let mut axis1: i8 = 0;
    let mut axis2: i8 = 0;
    let mut tail: i8 = 0;
    let mut n1: i32 = 0;
    let mut n2: i32 = 0;
    if (!found
        || !hdr_line(&raw mut in_, &raw mut line as *mut i8)
        || sscanf(
            &raw mut line as *mut i8,
            c" %c%c %6d %c%c %6d %c".as_ptr().cast_mut(),
            &raw mut sign1,
            &raw mut axis1,
            &raw mut n1,
            &raw mut sign2,
            &raw mut axis2,
            &raw mut n2,
            &raw mut tail,
        ) != 6
        || ((axis1 as i32) != 89 && (axis1 as i32) != 88)
        || (axis2 as i32) != (if (axis1 as i32) == 88 { 89 } else { 88 })
        || ((sign1 as i32) != 45 && (sign1 as i32) != 43)
        || ((sign2 as i32) != 45 && (sign2 as i32) != 43)
        || n1 < 1
        || n2 < 1
        || n1 > 16384
        || n2 > 16384
        || (n1 as usize) * (n2 as usize) > 16777216usize)
    {
        return false;
    }
    let w: i32 = if (axis1 as i32) == 88 { n1 } else { n2 };
    let h: i32 = if (axis1 as i32) == 88 { n2 } else { n1 };
    let out: *mut u32 = (malloc(((w as usize) * (h as usize) * size_of::<u32>())) as *mut u32);
    let row: *mut u8 = malloc((n2 as usize) * 4usize) as *mut u8;
    let mut ok: bool = !out.is_null() && !row.is_null();
    {
        let mut i: i32 = 0;
        'cycle2: while (i < n1 && (ok as i32) != 0) {
            {
                if !hdr_row(&raw mut in_, row, n2) {
                    ok = false;
                    break 'cycle2;
                }
                let m: i32 = if (sign1 as i32) == 43 {
                    i
                } else {
                    (n1 - 1 - i)
                };
                {
                    let mut j: i32 = 0;
                    while j < n2 {
                        {
                            let k: i32 = if (sign2 as i32) == 43 {
                                j
                            } else {
                                (n2 - 1 - j)
                            };
                            let x: i32 = if (axis1 as i32) == 88 { m } else { k };
                            let y: i32 = h - 1 - (if (axis1 as i32) == 88 { k } else { m });
                            let v0: *mut u8 = row.offset((4 * j) as isize);
                            (*out.offset((y * w + x) as isize)) =
                                (((((*v0.offset(3isize) as u32) << 24)
                                    | ((*v0.offset(0isize) as u32) << 16))
                                    | ((*v0.offset(1isize) as u32) << 8))
                                    | (*v0.offset(2isize) as u32));
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(row as *mut c_void);
    if !ok {
        free(out as *mut c_void);
        return false;
    }
    (*width) = w;
    (*height) = h;
    (*pixels) = out;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn import_hdr(path: *mut u16, img: *mut Json) -> bool {
    let mut attr: _WIN32_FILE_ATTRIBUTE_DATA = zeroed::<_WIN32_FILE_ATTRIBUTE_DATA>();
    if (GetFileAttributesExW(path, GetFileExInfoStandard, &raw mut attr as *mut c_void) == 0
        || attr.nFileSizeHigh != 0
        || attr.nFileSizeLow < 16u32
        || attr.nFileSizeLow > 12u32 * 1024u32 * 1024u32)
    {
        return false;
    }
    let f: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    if f.is_null() {
        return false;
    }
    let bytes: u32 = attr.nFileSizeLow;
    let data: *mut u8 = malloc(bytes as usize) as *mut u8;
    let mut pixels: *mut u32 = null_mut::<u32>();
    let mut w: i32 = 0;
    let mut h: i32 = 0;
    let ok: bool = !data.is_null()
        && fread(data as *mut c_void, 1usize, bytes as usize, f) == (bytes as usize)
        && fgetc(f) == (-1i32)
        && ferror(f) == 0
        && (read_hdr(
            data,
            bytes as usize,
            &raw mut pixels,
            &raw mut w,
            &raw mut h,
        ) as i32)
            != 0
        && (embed_bytes(
            img,
            data,
            bytes,
            c"data:application/octet-stream;base64,".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    free(pixels as *mut c_void);
    free(data as *mut c_void);
    fclose(f);
    if ok {
        let mut name: [i8; 1024] = [0; 1024];
        let base: *mut u16 = wcsrchr(path, 92u16);
        if (WideCharToMultiByte(
            65001u32,
            0u32,
            if !base.is_null() {
                base.offset(1isize)
            } else {
                path
            },
            -1i32,
            &raw mut name as *mut i8,
            ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            strcpy(&raw mut name as *mut i8, c"Panorama".as_ptr().cast_mut());
        }
        setstr(img, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
        setnum(img, c"width".as_ptr().cast_mut(), w as f64);
        setnum(img, c"height".as_ptr().cast_mut(), h as f64);
        setbool(img, c"hdr".as_ptr().cast_mut(), true);
    }
    return ok;
}

unsafe fn decode_hdr(url: *mut i8, out: *mut *mut u32, w: *mut i32, h: *mut i32) -> bool {
    let prefix: *mut i8 = strstr(url, c";base64,".as_ptr().cast_mut());
    if prefix.is_null()
        || prefix.offset_from(url) > 72isize
        || strncmp(url, c"data:".as_ptr().cast_mut(), 5usize) != 0
    {
        return false;
    }
    let base: *mut i8 = prefix.offset(8isize);
    let len: usize = strlen(base);
    let mut bytes: u32 = 0u32;
    if (len == 0
        || len > ((16u32 * 1024u32 * 1024u32) as usize)
        || CryptStringToBinaryA(
            base,
            len as u32,
            1u32,
            null_mut::<u8>(),
            &raw mut bytes,
            null_mut::<u32>(),
            null_mut::<u32>(),
        ) == 0
        || bytes == 0)
    {
        return false;
    }
    let raw: *mut u8 = malloc(bytes as usize) as *mut u8;
    let ok: bool = (!raw.is_null()
        && CryptStringToBinaryA(
            base,
            len as u32,
            1u32,
            raw,
            &raw mut bytes,
            null_mut::<u32>(),
            null_mut::<u32>(),
        ) != 0
        && (read_hdr(raw, bytes as usize, out, w, h) as i32) != 0);
    free(raw as *mut c_void);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Backdrop {
    pub refs: i32,
    pub src: *mut i8,
    pub hdr: bool,
    pub pixels: *mut u32,
    pub w: i32,
    pub h: i32,
}
static mut active_backdrop: *mut Backdrop = unsafe { null_mut::<Backdrop>() };
unsafe fn release_backdrop(b: *mut Backdrop) {
    if !b.is_null() && _InterlockedDecrement(&raw mut (*b).refs) == 0 {
        free((*b).src as *mut c_void);
        free((*b).pixels as *mut c_void);
        free(b as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn clear_backdrop() {
    release_backdrop(active_backdrop);
    active_backdrop = null_mut::<Backdrop>();
}

#[no_mangle]
pub unsafe extern "C" fn sky_free(s: *mut Sky) {
    release_backdrop((*s).image as *mut Backdrop);
    (*s) = zeroed::<Sky>();
}

#[no_mangle]
pub unsafe extern "C" fn backdrop_image(s: *mut Sky, asset: *mut Json) {
    let data: *mut i8 = text(asset, c"src".as_ptr().cast_mut());
    let length0: usize = strlen(data);
    let hdr: bool = flag(asset, c"hdr".as_ptr().cast_mut());
    if length0 == 0 || length0 > ((16u32 * 1024u32 * 1024u32) as usize) {
        return;
    }
    let mut b: *mut Backdrop = active_backdrop;
    if b.is_null() || ((*b).hdr as i32) != (hdr as i32) || !(strcmp((*b).src, data) == 0) {
        clear_backdrop();
        b = (calloc(1usize, size_of::<Backdrop>()) as *mut Backdrop);
        if b.is_null() {
            return;
        }
        (*b).refs = 1;
        (*b).hdr = hdr;
        (*b).src = (resize(null_mut::<c_void>(), length0 + 1usize) as *mut i8);
        memcpy(
            (*b).src as *mut c_void,
            data as *mut c_void,
            length0 + 1usize,
        );
        if hdr {
            decode_hdr(data, &raw mut (*b).pixels, &raw mut (*b).w, &raw mut (*b).h);
        } else {
            let ref_: *mut Json = node(OBJECT);
            setstr(ref_, c"dataUrl".as_ptr().cast_mut(), data);
            decode_picture(
                ref_,
                4096,
                &raw mut (*b).pixels,
                &raw mut (*b).w,
                &raw mut (*b).h,
            );
            drop(ref_);
        }
        active_backdrop = b;
    }
    _InterlockedIncrement(&raw mut (*b).refs);
    (*s).image = b as *mut c_void;
    (*s).pixels = (*b).pixels;
    (*s).w = (*b).w;
    (*s).h = (*b).h;
    (*s).hdr = hdr;
}
