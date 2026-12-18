use crate::*;
const OBJECT_LIMIT: i32 = 8192;
const IMAGE_LIMIT: i32 = 2048;
const MAX_CLIP_DEPTH: i32 = 64;
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfImage {
    pub hash: u64,
    pub obj: i32,
    pub w: i32,
    pub h: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Pdf {
    pub file: *mut c_void,
    pub offsets: [i64; 8193],
    pub n: i32,
    pub font: i32,
    pub info: i32,
    pub factory: *mut IWICImagingFactory,
    pub images: [PdfImage; 2048],
    pub nimages: i32,
    pub style: SheetStyle,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfPen {
    pub color: u32,
    pub width: f64,
    pub style: i32,
    pub n: i32,
    pub dash: [u32; 8],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfBrush {
    pub color: u32,
    pub none: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfFont {
    pub size: i32,
    pub angle: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
union PdfObjectPart0 {
    pub brush: PdfBrush,
    pub pen: PdfPen,
    pub font: PdfFont,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfObject {
    pub type_: i32,
    pub anon: PdfObjectPart0,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfState {
    pub origin: V,
    pub window: V,
    pub extent: V,
    pub viewport: V,
    pub pos: V,
    pub pen: PdfPen,
    pub brush: PdfBrush,
    pub font: PdfFont,
    pub text: u32,
    pub bg: u32,
    pub align: u32,
    pub mode: i32,
    pub fill: i32,
    pub clip: tagRECT,
}
const BLOCK_BYTES: i32 = 32768;
const HASH_SIZE: i32 = 16384;
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfStream {
    pub out: *mut c_void,
    pub length_id: i32,
    pub start: i64,
    pub bits: u32,
    pub count: u32,
    pub sum1: u32,
    pub sum2: u32,
    pub size: u32,
    pub total: u32,
    pub compressed: bool,
    pub failed: bool,
    pub buffer: [u8; 32768],
    pub head: [u16; 16384],
    pub prev: [u16; 32768],
}
unsafe fn stream_bits(s: *mut PdfStream, code: u32, n: u32) {
    (*s).bits |= code << (*s).count;
    (*s).count += n;
    while (*s).count >= 8u32 {
        fputc(((*s).bits & 255u32) as i32, (*s).out);
        (*s).bits >>= 8;
        (*s).count -= 8u32;
    }
}

unsafe fn huffman(s: *mut PdfStream, mut code: u32, n: u32) {
    let mut reverse: u32 = 0u32;
    {
        let mut i: u32 = 0u32;
        while i < n {
            {
                reverse = reverse * 2u32 + (code & 1u32);
                code >>= 1;
            }
            i += 1;
        }
    }
    stream_bits(s, reverse, n);
}

unsafe fn literal(s: *mut PdfStream, symbol: u32) {
    if symbol <= 143u32 {
        huffman(s, 48u32 + symbol, 8u32);
    } else if symbol <= 255u32 {
        huffman(s, (400u32 + symbol) - 144u32, 9u32);
    } else if symbol <= 279u32 {
        huffman(s, symbol - 256u32, 7u32);
    } else {
        huffman(s, (192u32 + symbol) - 280u32, 8u32);
    }
}

unsafe fn repeat_bytes(s: *mut PdfStream, length0: u32, distance: u32) {
    static mut lengths: [u32; 29] = unsafe {
        [
            3u32, 4u32, 5u32, 6u32, 7u32, 8u32, 9u32, 10u32, 11u32, 13u32, 15u32, 17u32, 19u32,
            23u32, 27u32, 31u32, 35u32, 43u32, 51u32, 59u32, 67u32, 83u32, 99u32, 115u32, 131u32,
            163u32, 195u32, 227u32, 258u32,
        ]
    };
    let mut k: u32 = 0u32;
    while (k < 28u32 && length0 >= (*(&raw mut lengths as *mut u32).offset((k + 1u32) as isize))) {
        k += 1;
    }
    literal(s, 257u32 + k);
    if k >= 8u32 && k < 28u32 {
        stream_bits(
            s,
            length0 - (*(&raw mut lengths as *mut u32).offset(k as isize)),
            k / 4u32 - 1u32,
        );
    }
    let offset: u32 = distance - 1u32;
    if offset < 4u32 {
        huffman(s, offset, 5u32);
    } else {
        let mut extra: u32 = 1u32;
        while (offset >> extra) >= 4u32 {
            extra += 1;
        }
        huffman(s, extra * 2u32 + (offset >> extra), 5u32);
        stream_bits(s, offset & ((1u32 << extra) - 1u32), extra);
    }
}

unsafe fn hash_position(s: *mut PdfStream, pos: u32) -> u32 {
    let b: *mut u8 = (&raw mut (*s).buffer as *mut u8).offset(pos as isize);
    let key: u32 = (((*b.offset(0isize) as u32) * 251u32 + (*b.offset(1isize) as u32)) * 251u32
        + (*b.offset(2isize) as u32))
        & ((HASH_SIZE - 1) as u32);
    let last: u32 = *(&raw mut (*s).head as *mut u16).offset(key as isize) as u32;
    (*(&raw mut (*s).prev as *mut u16).offset(pos as isize)) = last as u16;
    (*(&raw mut (*s).head as *mut u16).offset(key as isize)) = (pos + 1u32) as u16;
    return last;
}

unsafe fn deflate_block(s: *mut PdfStream, last: bool) {
    let data: *mut u8 = &raw mut (*s).buffer as *mut u8;
    {
        let mut i: u32 = 0u32;
        while i < (*s).size {
            {
                (*s).sum1 += *data.offset(i as isize) as u32;
                if (*s).sum1 >= 65521u32 {
                    (*s).sum1 -= 65521u32;
                }
                (*s).sum2 += (*s).sum1;
                if (*s).sum2 >= 65521u32 {
                    (*s).sum2 -= 65521u32;
                }
            }
            i += 1;
        }
    }
    stream_bits(s, if (last as i32) != 0 { 3u32 } else { 2u32 }, 3u32);
    memset(
        (&raw mut (*s).head as *mut u16) as *mut c_void,
        0,
        size_of::<[u16; 16384]>(),
    );
    let mut i: u32 = 0u32;
    while i + 2u32 < (*s).size {
        let mut match_: u32 = hash_position(s, i);
        let mut best: u32 = 2u32;
        let mut distance: u32 = 0u32;
        let limit: u32 = if (*s).size - i > 258u32 {
            258u32
        } else {
            ((*s).size - i)
        };
        {
            let mut attempts: i32 = 0;
            'cycle3: while attempts < 12 && match_ != 0 {
                {
                    let at0: u32 = match_ - 1u32;
                    let mut run: u32 = 0u32;
                    if (*data.offset((at0 + best) as isize) as i32)
                        == (*data.offset((i + best) as isize) as i32)
                    {
                        while (run < limit
                            && (*data.offset((at0 + run) as isize) as i32)
                                == (*data.offset((i + run) as isize) as i32))
                        {
                            run += 1;
                        }
                        if run > best {
                            best = run;
                            distance = i - at0;
                            if best == limit {
                                break 'cycle3;
                            }
                        }
                    }
                    match_ = *(&raw mut (*s).prev as *mut u16).offset(at0 as isize) as u32;
                }
                attempts += 1;
            }
        }
        if distance != 0 {
            repeat_bytes(s, best, distance);
            {
                let mut k: u32 = 1u32;
                while k < best && i + k + 2u32 < (*s).size {
                    hash_position(s, i + k);
                    k += 1;
                }
            }
            i += best;
        } else {
            literal(
                s,
                *data.offset({
                    let place = &raw mut i;
                    let old = *place;
                    *place += 1;
                    old
                } as isize) as u32,
            );
        }
    }
    while i < (*s).size {
        literal(
            s,
            *data.offset({
                let place = &raw mut i;
                let old = *place;
                *place += 1;
                old
            } as isize) as u32,
        );
    }
    literal(s, 256u32);
    if last {
        if (*s).count != 0 {
            stream_bits(s, 0u32, 8u32 - (*s).count);
        }
        fputc(((*s).sum2 >> 8) as i32, (*s).out);
        fputc(((*s).sum2 & 255u32) as i32, (*s).out);
        fputc(((*s).sum1 >> 8) as i32, (*s).out);
        fputc(((*s).sum1 & 255u32) as i32, (*s).out);
    }
    (*s).size = 0u32;
}

unsafe fn stream_flush(s: *mut PdfStream, last: bool) {
    if (*s).failed {
        return;
    }
    if !(*s).compressed {
        (*s).compressed = !last || (*s).size >= 12288u32;
        fprintf(
            (*s).out,
            c"/Length %d 0 R %s>>\nstream\n".as_ptr().cast_mut(),
            (*s).length_id,
            if ((*s).compressed as i32) != 0 {
                c"/Filter /FlateDecode ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        (*s).start = _ftelli64((*s).out);
        if (*s).start < 0i64 {
            (*s).failed = true;
            return;
        }
        if (*s).compressed {
            fputc(120, (*s).out);
            fputc(1, (*s).out);
            (*s).sum1 = 1u32;
        }
    }
    if (*s).compressed {
        deflate_block(s, last);
    } else if fwrite(
        (&raw mut (*s).buffer as *mut u8) as *mut c_void,
        1usize,
        (*s).size as usize,
        (*s).out,
    ) != ((*s).size as usize)
    {
        (*s).failed = true;
    }
    let end: i64 = _ftelli64((*s).out);
    if end < (*s).start || end > 512i64 * 1024i64 * 1024i64 || ferror((*s).out) != 0 {
        (*s).failed = true;
    }
}

unsafe fn stream_data(s: *mut PdfStream, data: *mut c_void, mut n: usize) {
    if n > ((128u32 * 1024u32 * 1024u32 - (*s).total) as usize) {
        (*s).failed = true;
        return;
    }
    (*s).total += n as u32;
    let mut src: *mut u8 = data as *mut u8;
    while !(*s).failed && n != 0 {
        if (*s).size == (BLOCK_BYTES as u32) {
            stream_flush(s, false);
            if (*s).failed {
                return;
            }
        }
        let space: u32 = (BLOCK_BYTES as u32) - (*s).size;
        let chunk: u32 = if n > (space as usize) {
            space
        } else {
            (n as u32)
        };
        memcpy(
            (&raw mut (*s).buffer as *mut u8).offset((*s).size as isize) as *mut c_void,
            src as *mut c_void,
            chunk as usize,
        );
        (*s).size += chunk;
        {
            let place = &raw mut src;
            *place = (*place).offset(chunk as isize);
            *place
        };
        n -= chunk as usize;
    }
}

unsafe fn stream_char(c: i32, s: *mut PdfStream) {
    let mut b: u8 = c as u8;
    stream_data(s, &raw mut b as *mut c_void, 1usize);
}

unsafe fn stream_text(text0: *mut i8, s: *mut PdfStream) {
    stream_data(s, text0 as *mut c_void, strlen(text0));
}

macro_rules! stream_format {
    ($stream:expr,$fmt:expr $(,$arg:expr)*) => {{
        let dest = $stream;
        let mut line = [0i8; 512];
        let n = snprintf(line.as_mut_ptr(), line.len(), $fmt $(,$arg)*);
        if n < 0 || n as usize >= line.len() { (*dest).failed = true; }
        else { stream_data(dest, line.as_mut_ptr().cast(), n as usize); }
    }}
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PdfPage {
    pub doc: *mut Pdf,
    pub stream: PdfStream,
    pub objects: *mut PdfObject,
    pub handles: u32,
    pub state: PdfState,
    pub stack: [PdfState; 64],
    pub depth: i32,
    pub w: i32,
    pub h: i32,
    pub last_clip: tagRECT,
    pub strokes: i32,
    pub clipped: bool,
    pub scan_images: bool,
    pub failed: bool,
    pub referenced: [bool; 2048],
    pub raster: *mut i32,
    pub nraster: i32,
    pub next: i32,
    pub measure: *mut c_void,
}
unsafe fn object(pdf: *mut Pdf, index: i32) -> bool {
    if (index < 1
        || index > OBJECT_LIMIT
        || (*(&raw mut (*pdf).offsets as *mut i64).offset(index as isize)) != 0)
    {
        return false;
    }
    let pos: i64 = _ftelli64((*pdf).file);
    if pos < 0i64 || pos > 512i64 * 1024i64 * 1024i64 {
        return false;
    }
    (*(&raw mut (*pdf).offsets as *mut i64).offset(index as isize)) = pos;
    if (*pdf).n < index {
        (*pdf).n = index;
    }
    return fprintf((*pdf).file, c"%d 0 obj\n".as_ptr().cast_mut(), index) > 0;
}

unsafe fn next_obj(pdf: *mut Pdf) -> i32 {
    return if (object(pdf, (*pdf).n + 1) as i32) != 0 {
        (*pdf).n
    } else {
        0
    };
}

unsafe fn finish_stream(d: *mut Pdf, s: *mut PdfStream) -> bool {
    stream_flush(s, true);
    let bytes: i64 = _ftelli64((*s).out) - (*s).start;
    if (((*s).failed as i32) != 0 || bytes <= 0i64 || bytes > ((128u32 * 1024u32 * 1024u32) as i64))
    {
        return false;
    }
    fputs(c"\nendstream\nendobj\n".as_ptr().cast_mut(), (*s).out);
    if !object(d, (*s).length_id) {
        return false;
    }
    fprintf((*s).out, c"%lld\nendobj\n".as_ptr().cast_mut(), bytes);
    return ferror((*s).out) == 0;
}

unsafe fn pdf_string(f: *mut c_void, s: *mut PdfStream, data: *mut u8, n: i32) {
    let mut buffer: [i8; 1024] = [0; 1024];
    let mut used: usize = 0usize;
    (*(&raw mut buffer as *mut i8).offset({
        let place = &raw mut used;
        let old = *place;
        *place += 1;
        old
    } as isize)) = 40 as i8;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let c: u8 = *data.offset(i as isize);
                if (c as i32) == 40 || (c as i32) == 41 || (c as i32) == 92 {
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 92 as i8;
                }
                if ((c as i32) < 32 || (c as i32) > 126) {
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 92 as i8;
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (48 + ((c as i32) >> 6)) as i8;
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (48 + (((c as i32) >> 3) & 7)) as i8;
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (48 + ((c as i32) & 7)) as i8;
                } else {
                    (*(&raw mut buffer as *mut i8).offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = c as i8;
                }
                if used > size_of::<[i8; 1024]>() - 5usize {
                    if !s.is_null() {
                        stream_data(s, (&raw mut buffer as *mut i8) as *mut c_void, used);
                    } else {
                        fwrite((&raw mut buffer as *mut i8) as *mut c_void, 1usize, used, f);
                    }
                    used = 0usize;
                }
            }
            i += 1;
        }
    }
    (*(&raw mut buffer as *mut i8).offset({
        let place = &raw mut used;
        let old = *place;
        *place += 1;
        old
    } as isize)) = 41 as i8;
    if !s.is_null() {
        stream_data(s, (&raw mut buffer as *mut i8) as *mut c_void, used);
    } else {
        fwrite((&raw mut buffer as *mut i8) as *mut c_void, 1usize, used, f);
    }
}

unsafe fn title_string(f: *mut c_void, title: *mut i8) {
    let mut w: [u16; 1024] = [0; 1024];
    wide(
        &raw mut w as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        title,
    );
    if strspn(
        title,
        c"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ -.,()/\\:_+"
            .as_ptr()
            .cast_mut(),
    ) == strlen(title)
        && strlen(title) < 1024usize
    {
        pdf_string(
            f,
            null_mut::<PdfStream>(),
            title as *mut u8,
            strlen(title) as i32,
        );
    } else {
        fputs(c"<FEFF".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while (*(&raw mut w as *mut u16).offset(i as isize)) != 0 {
                fprintf(
                    f,
                    c"%04x".as_ptr().cast_mut(),
                    *(&raw mut w as *mut u16).offset(i as isize) as i32,
                );
                i += 1;
            }
        }
        fputc(62, f);
    }
}

unsafe fn finish_pdf(d: *mut Pdf, layout: *mut Json) -> bool {
    let f: *mut c_void = (*d).file;
    static mut faces: [*mut i8; 4] = unsafe {
        [
            c"Helvetica".as_ptr().cast_mut(),
            c"Helvetica-Bold".as_ptr().cast_mut(),
            c"Helvetica-Oblique".as_ptr().cast_mut(),
            c"Helvetica-BoldOblique".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                if !object(d, (*d).font + i) {
                    return false;
                }
                fprintf(f, c"<< /Type /Font /Subtype /Type1 /BaseFont /%s /Encoding /WinAnsiEncoding >>\nendobj\n".as_ptr().cast_mut(),  *(( &raw mut faces  as *mut *mut i8)).offset(i as isize) );
            }
            i += 1;
        }
    }
    if !object(d, (*d).info) {
        return false;
    }
    let block: *mut Json = get(layout, c"titleBlock".as_ptr().cast_mut());
    let name: *mut i8 = text(block, c"project".as_ptr().cast_mut());
    fputs(
        c"<< /Producer (Open Architect) /Title ".as_ptr().cast_mut(),
        f,
    );
    title_string(
        f,
        if (*name as i32) != 0 {
            name
        } else {
            c"Construction Sheets".as_ptr().cast_mut()
        },
    );
    let author: *mut i8 = if (*text(block, c"designer".as_ptr().cast_mut()) as i32) != 0 {
        text(block, c"designer".as_ptr().cast_mut())
    } else {
        text(block, c"company".as_ptr().cast_mut())
    };
    if (*author) != 0 {
        fputs(c" /Author ".as_ptr().cast_mut(), f);
        title_string(f, author);
    }
    let mut now: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
    GetSystemTime(&raw mut now);
    fprintf(
        f,
        c" /CreationDate (D:%04u%02u%02u%02u%02u%02uZ) >>\nendobj\n"
            .as_ptr()
            .cast_mut(),
        now.wYear as i32,
        now.wMonth as i32,
        now.wDay as i32,
        now.wHour as i32,
        now.wMinute as i32,
        now.wSecond as i32,
    );
    let xref: i64 = _ftelli64(f);
    if xref < 0i64 || xref > 512i64 * 1024i64 * 1024i64 {
        return false;
    }
    fprintf(
        f,
        c"xref\n0 %d\n0000000000 65535 f\r\n".as_ptr().cast_mut(),
        (*d).n + 1,
    );
    {
        let mut i: i32 = 1;
        while i <= (*d).n {
            {
                if ((*(&raw mut (*d).offsets as *mut i64).offset(i as isize)) <= 0i64) {
                    return false;
                }
                fprintf(
                    f,
                    c"%010lld 00000 n\r\n".as_ptr().cast_mut(),
                    *(&raw mut (*d).offsets as *mut i64).offset(i as isize),
                );
            }
            i += 1;
        }
    }
    fprintf(
        f,
        c"trailer\n<< /Size %d /Root 1 0 R /Info %d 0 R >>\nstartxref\n%lld\n%%%%EOF\n"
            .as_ptr()
            .cast_mut(),
        (*d).n + 1,
        (*d).info,
        xref,
    );
    return ferror(f) == 0;
}

unsafe fn rgb(f: *mut PdfStream, c: u32, stroke: bool) {
    let op: *mut i8 = if (stroke as i32) != 0 {
        c"RG".as_ptr().cast_mut()
    } else {
        c"rg".as_ptr().cast_mut()
    };
    if c == 0 {
        stream_format!(f, c"0 0 0 %s\n".as_ptr().cast_mut(), op);
    } else if (c
        == ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32) | ((255u8 as u32) << 16)))
    {
        stream_format!(f, c"1 1 1 %s\n".as_ptr().cast_mut(), op);
    } else {
        stream_format!(
            f,
            c"%.4f %.4f %.4f %s\n".as_ptr().cast_mut(),
            ((((((c as u64) & (255u64)) as u8) as i32) as f64) / 255.0f64),
            (((((((((c as u16) as i32) >> 8) as u64) & (255u64)) as u8) as i32) as f64) / 255.0f64),
            (((((((c >> 16) as u64) & (255u64)) as u8) as i32) as f64) / 255.0f64),
            op
        );
    }
}

unsafe fn point_pdf(s: *mut PdfState, x: f64, y: f64) -> V {
    return v(
        (*s).origin.x + ((x - (*s).window.x) * (*s).viewport.x) / (*s).extent.x,
        (*s).origin.y + ((y - (*s).window.y) * (*s).viewport.y) / (*s).extent.y,
    );
}

unsafe fn clip_rect(s: *mut PdfState, r: _RECTL) -> tagRECT {
    let lo: V = point_pdf(s, r.left as f64, r.top as f64);
    let hi: V = point_pdf(s, r.right as f64, r.bottom as f64);
    return tagRECT {
        left: round(lo.x) as i32,
        top: round(lo.y) as i32,
        right: round(hi.x) as i32,
        bottom: round(hi.y) as i32,
    };
}

unsafe fn flush_lines(p: *mut PdfPage) {
    if (*p).strokes != 0 {
        stream_text(c"S\n".as_ptr().cast_mut(), &raw mut (*p).stream);
        (*p).strokes = 0;
    }
}

unsafe fn clipping(p: *mut PdfPage) -> bool {
    let mut r: tagRECT = (*p).state.clip;
    if IsRectEmpty(&raw mut r) != 0 {
        return false;
    }
    if !(*p).clipped || EqualRect(&raw mut r, &raw mut (*p).last_clip) == 0 {
        flush_lines(p);
        if (*p).clipped {
            stream_text(c"Q\n".as_ptr().cast_mut(), &raw mut (*p).stream);
        }
        stream_format!(
            (&raw mut (*p).stream),
            c"q %ld %ld %ld %ld re W n\n".as_ptr().cast_mut(),
            (r).left,
            (r).top,
            ((r).right - (r).left),
            ((r).bottom - (r).top)
        );
        (*p).last_clip = r;
        (*p).clipped = true;
    }
    return true;
}

unsafe fn pen_style(p: *mut PdfPage) {
    let mut pen: PdfPen = (*p).state.pen;
    let f: *mut PdfStream = &raw mut (*p).stream;
    rgb(f, pen.color, true);
    let width: f64 = if ((*(*p).doc).style.fine as i32) != 0 {
        fmin(pen.width, (0.13f64 * 102.0f64) / 25.4f64)
    } else {
        pen.width
    };
    stream_format!(f, c"%.3f w ".as_ptr().cast_mut(), fmax(0.35f64, width));
    'cases1: {
        match pen.style {
            1 => {
                stream_text(c"[6 4] 0 d\n".as_ptr().cast_mut(), f);
            }
            2 => {
                stream_text(c"[1 3] 0 d\n".as_ptr().cast_mut(), f);
            }
            3 => {
                stream_text(c"[6 3 1 3] 0 d\n".as_ptr().cast_mut(), f);
            }
            4 => {
                stream_text(c"[6 3 1 3 1 3] 0 d\n".as_ptr().cast_mut(), f);
            }
            7 => {
                stream_char(91, f);
                {
                    let mut k: i32 = 0;
                    while k < pen.n {
                        stream_format!(
                            f,
                            c"%lu ".as_ptr().cast_mut(),
                            (if ((*((&raw mut (pen).dash) as *mut u32).offset(k as isize)) != 0) {
                                (*((&raw mut (pen).dash) as *mut u32).offset(k as isize))
                            } else {
                                (1u32)
                            })
                        );
                        k += 1;
                    }
                }
                stream_text(c"] 0 d\n".as_ptr().cast_mut(), f);
            }
            _ => {
                stream_text(c"[] 0 d\n".as_ptr().cast_mut(), f);
            }
        }
    }
}

unsafe fn begin_shape(p: *mut PdfPage, closed: bool) -> bool {
    flush_lines(p);
    if !clipping(p) {
        return false;
    }
    let fill: bool = (closed as i32) != 0 && !(*p).state.brush.none;
    let stroke: bool = (*p).state.pen.style != 5;
    if stroke {
        pen_style(p);
    }
    if fill {
        rgb(&raw mut (*p).stream, (*p).state.brush.color, false);
    }
    return (stroke as i32) != 0 || (fill as i32) != 0;
}

unsafe fn end_shape(p: *mut PdfPage, closed: bool) {
    let fill: bool = (closed as i32) != 0 && !(*p).state.brush.none;
    let stroke: bool = (*p).state.pen.style != 5;
    if closed {
        stream_text(c"h ".as_ptr().cast_mut(), &raw mut (*p).stream);
    }
    stream_text(
        if (fill as i32) != 0 {
            (if (stroke as i32) != 0 {
                c"B".as_ptr().cast_mut()
            } else {
                c"f".as_ptr().cast_mut()
            })
        } else {
            c"S".as_ptr().cast_mut()
        },
        &raw mut (*p).stream,
    );
    if (fill as i32) != 0 && (*p).state.fill != 2 {
        stream_char(42, &raw mut (*p).stream);
    }
    stream_char(10, &raw mut (*p).stream);
}

unsafe fn line_to(p: *mut PdfPage, pt: _POINTL) {
    let s: *mut PdfState = &raw mut (*p).state;
    let end: V = point_pdf(s, pt.x as f64, pt.y as f64);
    if (*s).pen.style != 5 && (clipping(p) as i32) != 0 {
        if (*p).strokes == 0 {
            pen_style(p);
        }
        stream_format!(
            (&raw mut (*p).stream),
            c"%.0f %.0f m %.0f %.0f l\n".as_ptr().cast_mut(),
            ((*s).pos).x,
            ((*s).pos).y,
            (end).x,
            (end).y
        );
        if {
            let place = &raw mut (*p).strokes;
            *place += 1;
            *place
        } >= 512
        {
            flush_lines(p);
        }
    }
    (*s).pos = end;
}

unsafe fn rectangle_pdf(p: *mut PdfPage, r: _RECTL, ellipse: bool) {
    if !begin_shape(p, true) {
        return;
    }
    let a: V = point_pdf(&raw mut (*p).state, r.left as f64, r.top as f64);
    let b: V = point_pdf(&raw mut (*p).state, r.right as f64, r.bottom as f64);
    if !ellipse {
        stream_format!(
            (&raw mut (*p).stream),
            c"%.0f %.0f %.0f %.0f re ".as_ptr().cast_mut(),
            (a).x,
            (a).y,
            ((b).x - (a).x),
            ((b).y - (a).y)
        );
    } else {
        let c: V = mul(add(a, b), 0.5f64);
        let radius: V = mul(sub(b, a), 0.5f64);
        let mut axis: V = V {
            x: radius.x,
            y: 0.0f64,
        };
        let mut tangent: V = V {
            x: 0.0f64,
            y: radius.y,
        };
        stream_format!(
            (&raw mut (*p).stream),
            c"%.3f %.3f m\n".as_ptr().cast_mut(),
            (b).x,
            (c).y
        );
        {
            let mut i: i32 = 0;
            while i < 4 {
                {
                    let p1: V = add(c, add(axis, mul(tangent, 0.55228475f64)));
                    let p2: V = add(c, add(tangent, mul(axis, 0.55228475f64)));
                    let end: V = add(c, tangent);
                    stream_format!(
                        (&raw mut (*p).stream),
                        c"%.3f %.3f %.3f %.3f %.3f %.3f c\n".as_ptr().cast_mut(),
                        (p1).x,
                        (p1).y,
                        (p2).x,
                        (p2).y,
                        (end).x,
                        (end).y
                    );
                    let next: V = mul(axis, -1i32 as f64);
                    axis = tangent;
                    tangent = next;
                }
                i += 1;
            }
        }
    }
    end_shape(p, true);
}

unsafe fn poly_pdf(p: *mut PdfPage, rec: *mut tagENHMETARECORD) {
    let short_points: bool = (*rec).iType >= 85u32;
    let kind: u32 = if (short_points as i32) != 0 {
        (((*rec).iType - 85u32) + 2u32)
    } else {
        (*rec).iType
    };
    let closed: bool = kind == 3u32;
    let curve: bool = kind == 2u32 || kind == 5u32;
    let to: bool = kind == 6u32 || kind == 5u32;
    let large: *mut tagEMRPOLYLINE = rec as *mut tagEMRPOLYLINE;
    let compact: *mut tagEMRPOLYLINE16 = rec as *mut tagEMRPOLYLINE16;
    if !begin_shape(p, closed) {
        return;
    }
    if to {
        stream_format!(
            (&raw mut (*p).stream),
            c"%.0f %.0f m ".as_ptr().cast_mut(),
            (((*p).state).pos).x,
            (((*p).state).pos).y
        );
    }
    {
        let mut i: u32 = 0u32;
        while i < (*large).cptl {
            {
                let pt: V = if (short_points as i32) != 0 {
                    point_pdf(
                        &raw mut (*p).state,
                        (*(&raw mut (*compact).apts as *mut tagPOINTS).offset(i as isize)).x as f64,
                        (*(&raw mut (*compact).apts as *mut tagPOINTS).offset(i as isize)).y as f64,
                    )
                } else {
                    point_pdf(
                        &raw mut (*p).state,
                        (*(&raw mut (*large).aptl as *mut _POINTL).offset(i as isize)).x as f64,
                        (*(&raw mut (*large).aptl as *mut _POINTL).offset(i as isize)).y as f64,
                    )
                };
                stream_format!(
                    (&raw mut (*p).stream),
                    c"%.0f %.0f ".as_ptr().cast_mut(),
                    (pt).x,
                    (pt).y
                );
                if i == 0 && !to {
                    stream_text(c"m ".as_ptr().cast_mut(), &raw mut (*p).stream);
                } else if !curve {
                    stream_text(c"l ".as_ptr().cast_mut(), &raw mut (*p).stream);
                } else if ((i + (to as u32)) % 3u32) == 0u32 {
                    stream_text(c"c ".as_ptr().cast_mut(), &raw mut (*p).stream);
                }
                if to {
                    (*p).state.pos = pt;
                }
            }
            i += 1;
        }
    }
    end_shape(p, closed);
}

static mut widths: [[i32; 95]; 2] = unsafe {
    [
        [
            278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556,
            556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667,
            667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722,
            667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500,
            556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278,
            556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
        ],
        [
            278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556,
            556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722,
            722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722,
            667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556,
            611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333,
            611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
        ],
    ]
};
unsafe fn advance(c: u8, bold: bool) -> i32 {
    if ((c as i32) >= 32 && (c as i32) <= 126) {
        return *((&raw mut widths as *mut [i32; 95]).offset(bold as isize) as *mut i32)
            .offset(((c as i32) - 32) as isize);
    }
    'cases1: {
        match c as i32 {
            133 | 151 | 153 => {
                return 1000;
            }
            145 | 146 => {
                return if (bold as i32) != 0 { 278 } else { 222 };
            }
            147 | 148 => {
                return if (bold as i32) != 0 { 500 } else { 333 };
            }
            149 => {
                return 350;
            }
            160 | 183 => {
                return 278;
            }
            169 | 174 => {
                return 737;
            }
            176 => {
                return 400;
            }
            181 => {
                return if (bold as i32) != 0 { 611 } else { 556 };
            }
            177 | 215 | 247 => {
                return 584;
            }
            178 | 179 => {
                return 333;
            }
            188 | 189 | 190 => {
                return 834;
            }
            _ => {
                return (if ((c as i32) >= 192 && (c as i32) <= 222) {
                    722
                } else {
                    (if (c as i32) >= 223 && (bold as i32) != 0 {
                        611
                    } else {
                        556
                    })
                });
            }
        }
    }
}

unsafe fn win_char(mut c: u16, unicode: *mut bool) -> u8 {
    'cases1: {
        match c as i32 {
            8242 => {
                return 39u8;
            }
            8243 => {
                return 34u8;
            }
            8722 | 8208 | 8209 => {
                return 45u8;
            }
            9 | 8201 | 8239 => {
                return 32u8;
            }
            _ => {}
        }
    }
    if ((c as i32) < 128) {
        return c as u8;
    }
    let mut fallback: i32 = 0;
    let mut x: i8 = 63 as i8;
    let ok: i32 = WideCharToMultiByte(
        1252u32,
        1024u32,
        &raw mut c,
        1,
        &raw mut x,
        1,
        c"?".as_ptr().cast_mut(),
        &raw mut fallback,
    );
    if ok == 0 || fallback != 0 {
        (*unicode) = true;
    }
    return x as u8;
}

/* Use the PDF type widths to size columns before preview, printing or export.
Reserve a full em for characters drawn by the Unicode outline path. */

#[no_mangle]
pub unsafe extern "C" fn paper_advance(c: u16, bold: bool) -> i32 {
    let mut unicode: bool = false;
    let code: u8 = win_char(c, &raw mut unicode);
    return if (unicode as i32) != 0 {
        1000
    } else {
        advance(code, bold)
    };
}

#[no_mangle]
pub unsafe extern "C" fn paper_text_width(s: *mut i8, bold: bool, upper: bool) -> f64 {
    if s.is_null() || (*s) == 0 {
        return 0.0f64;
    }
    let mut local: [u16; 256] = [0; 256];
    let mut n: i32 = MultiByteToWideChar(
        65001u32,
        0u32,
        s,
        -1i32,
        &raw mut local as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let mut w: *mut u16 = &raw mut local as *mut u16;
    if n == 0 {
        n = MultiByteToWideChar(65001u32, 0u32, s, -1i32, null_mut::<u16>(), 0);
        if n == 0 || n > 65537 {
            return 360.0f64;
        }
        w = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<u16>())) as *mut u16);
        n = MultiByteToWideChar(65001u32, 0u32, s, -1i32, w, n);
    }
    if (upper as i32) != 0 && n > 1 {
        CharUpperBuffW(w, (n as u32) - 1u32);
    }
    let mut width: i32 = 0;
    {
        let mut i: i32 = 0;
        while i + 1 < n {
            {
                width += paper_advance(*w.offset(i as isize), bold);
                if ((*w.offset(i as isize) as i32) >= 55296
                    && (*w.offset(i as isize) as i32) <= 56319
                    && (*w.offset((i + 1) as isize) as i32) >= 56320
                    && (*w.offset((i + 1) as isize) as i32) <= 57343)
                {
                    i += 1;
                }
            }
            i += 1;
        }
    }
    if w != (&raw mut local as *mut u16) {
        free(w as *mut c_void);
    }
    return (width as f64) / 1000.0f64;
}

/* When the standard fonts do not cover a label, keep the original UTF-16
value as ActualText and draw its native outlines in the same text frame. */

unsafe fn outline_label(
    p: *mut PdfPage,
    s: *mut u16,
    n: i32,
    width: f64,
    size: f64,
    glyphs: bool,
) -> bool {
    let style: PdfFont = (*p).state.font;
    let dc: *mut c_void = (*p).measure;
    let font: *mut c_void = CreateFontW(
        -256i32,
        0,
        0,
        0,
        if (style.bold as i32) != 0 { 700 } else { 400 },
        style.italic as u32,
        0u32,
        0u32,
        1u32,
        4u32,
        0u32,
        4u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    let old: *mut c_void = if !font.is_null() {
        SelectObject(dc, font)
    } else {
        null_mut::<c_void>()
    };
    if old.is_null() {
        if !font.is_null() {
            DeleteObject(font);
        }
        return false;
    }
    SetTextAlign(dc, (24 | 0) as u32);
    SetBkMode(dc, 1);
    let mut ext: tagSIZE = zeroed::<tagSIZE>();
    let mut ok: bool = (if (glyphs as i32) != 0 {
        ((GetTextExtentPointI(dc, s, n, &raw mut ext) != 0) as i32)
    } else {
        ((GetTextExtentPoint32W(dc, s, n, &raw mut ext) != 0) as i32)
    }) != 0;
    ok = ((ok as i32) != 0
        && ext.cx > 0
        && BeginPath(dc) != 0
        && ExtTextOutW(
            dc,
            0,
            0,
            (if (glyphs as i32) != 0 { 16 } else { 0 }) as u32,
            null_mut::<tagRECT>(),
            s,
            n as u32,
            null_mut::<i32>(),
        ) != 0
        && EndPath(dc) != 0);
    let np: i32 = (if (ok as i32) != 0 {
        GetPath(dc, null_mut::<tagPOINT>(), null_mut::<u8>(), 0)
    } else {
        0
    });
    ok = np > 0 && np < 1000000;
    let points: *mut tagPOINT = ((if (ok as i32) != 0 {
        calloc(np as usize, size_of::<tagPOINT>())
    } else {
        null_mut::<c_void>()
    }) as *mut tagPOINT);
    let types: *mut u8 = ((if (ok as i32) != 0 {
        calloc(np as usize, 1usize)
    } else {
        null_mut::<c_void>()
    }) as *mut u8);
    ok = !points.is_null() && !types.is_null() && GetPath(dc, points, types, np) == np;
    if ok {
        let f: *mut PdfStream = &raw mut (*p).stream;
        stream_format!(
            f,
            c"q %.8f 0 0 %.8f 0 0 cm\n".as_ptr().cast_mut(),
            (width / ((ext).cx as f64)),
            (size / 256.0f64)
        );
        {
            let mut i: i32 = 0;
            while i < np {
                {
                    let kind: i32 = (*types.offset(i as isize) as i32) & (!1);
                    if kind == 4 && i + 2 < np {
                        {
                            let mut j: i32 = 0;
                            while j < 3 {
                                stream_format!(
                                    f,
                                    c"%ld %ld ".as_ptr().cast_mut(),
                                    (*(points).offset((i + j) as isize)).x,
                                    (*(points).offset((i + j) as isize)).y
                                );
                                j += 1;
                            }
                        }
                        stream_text(c"c\n".as_ptr().cast_mut(), f);
                        i += 2;
                    } else {
                        stream_format!(
                            f,
                            c"%ld %ld %c\n".as_ptr().cast_mut(),
                            (*(points).offset(i as isize)).x,
                            (*(points).offset(i as isize)).y,
                            (if (kind == 6) { 109 } else { 108 })
                        );
                    }
                    if ((*types.offset(i as isize) as i32) & 1) != 0 {
                        stream_text(c"h\n".as_ptr().cast_mut(), f);
                    }
                }
                i += 1;
            }
        }
        stream_text(c"f Q\n".as_ptr().cast_mut(), f);
    }
    free(types as *mut c_void);
    free(points as *mut c_void);
    AbortPath(dc);
    SelectObject(dc, old);
    DeleteObject(font);
    return ok;
}

unsafe fn text_pdf(p: *mut PdfPage, r: *mut tagEMREXTTEXTOUTA) -> bool {
    let s: *mut PdfState = &raw mut (*p).state;
    let t: *mut tagEMRTEXT = &raw mut (*r).emrtext;
    if (*t).nChars == 0 || !clipping(p) {
        return true;
    }
    if (*t).nChars > 65535u32 || (*t).offString + (*t).nChars * 2u32 > (*r).emr.nSize {
        return false;
    }
    let n: i32 = (*t).nChars as i32;
    let w: *mut u16 = (r as *mut u8).offset((*t).offString as isize) as *mut u16;
    let dx: *mut i32 = (if (*t).offDx != 0 && (*t).offDx + (*t).nChars * 4u32 <= (*r).emr.nSize {
        ((r as *mut u8).offset((*t).offDx as isize) as *mut i32)
    } else {
        null_mut::<i32>()
    });
    let buf: *mut u8 = malloc(n as usize) as *mut u8;
    if buf.is_null() {
        return false;
    }
    let glyphs: bool = ((*t).fOptions & 16u32) != 0u32;
    let mut unicode: bool = glyphs;
    let mut width: f64 = 0.0f64;
    let mut advance0: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*buf.offset(i as isize)) = (if (glyphs as i32) != 0 {
                    63
                } else {
                    (win_char(*w.offset(i as isize), &raw mut unicode) as i32)
                }) as u8;
                advance0 += advance(*buf.offset(i as isize), (*s).font.bold) as f64;
                if !dx.is_null() {
                    width += *dx.offset(i as isize) as f64;
                }
            }
            i += 1;
        }
    }
    let size: f64 =
        clamp((*s).font.size as f64, 1.0f64, 10000.0f64) * fabs((*s).viewport.y / (*s).extent.y);
    let normal: f64 = (size * advance0) / 1000.0f64;
    width = if width > 0.0f64 {
        (width * fabs((*s).viewport.x / (*s).extent.x))
    } else {
        normal
    };
    let angle: f64 = (-(*s).font.angle as f64) * (3.141592653589793f64 / 1800.0f64);
    let c: f64 = cos(angle);
    let sn: f64 = sin(angle);
    let mut pos: V = point_pdf(s, (*t).ptlReference.x as f64, (*t).ptlReference.y as f64);
    let horizontal: u32 = (*s).align & 6u32;
    let vertical: u32 = (*s).align & 24u32;
    let x: f64 = if horizontal == 6u32 {
        ((-width) * 0.5f64)
    } else {
        (if horizontal == 2u32 { (-width) } else { 0.0f64 })
    };
    let y: f64 = if vertical == 24u32 {
        0.0f64
    } else {
        (if vertical == 8u32 {
            ((-0.24f64) * size)
        } else {
            (1.04f64 * size)
        })
    };
    pos = add(pos, v(x * c - y * sn, x * sn + y * c));
    let f: *mut PdfStream = &raw mut (*p).stream;
    stream_text(c"q\n".as_ptr().cast_mut(), f);
    if ((*t).fOptions & 4u32) != 0 {
        let clip: tagRECT = clip_rect(s, (*t).rcl);
        stream_format!(
            f,
            c"%ld %ld %ld %ld re W n\n".as_ptr().cast_mut(),
            (clip).left,
            (clip).top,
            ((clip).right - (clip).left),
            ((clip).bottom - (clip).top)
        );
    }
    stream_format!(
        f,
        c"%.7f %.7f %.7f %.7f %.3f %.3f cm\n".as_ptr().cast_mut(),
        c,
        sn,
        (-sn),
        c,
        (pos).x,
        (pos).y
    );
    if (*s).mode == 2 {
        rgb(f, (*s).bg, false);
        stream_format!(
            f,
            c"0 %.3f %.3f %.3f re f\n".as_ptr().cast_mut(),
            ((-size) * 1.04f64),
            width,
            (size * 1.31f64)
        );
    }
    rgb(f, (*s).text, false);
    if (unicode as i32) != 0 && !glyphs {
        stream_text(c"/Span << /ActualText <FEFF".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < n {
                stream_format!(
                    f,
                    c"%04X".as_ptr().cast_mut(),
                    ((*(w).offset(i as isize)) as i32)
                );
                i += 1;
            }
        }
        stream_text(c"> >> BDC\n".as_ptr().cast_mut(), f);
    }
    let outlined: bool =
        (unicode as i32) != 0 && (outline_label(p, w, n, width, size, glyphs) as i32) != 0;
    if !glyphs || !outlined {
        let font: i32 = 1 + ((*s).font.bold as i32) + 2 * ((*s).font.italic as i32);
        stream_format!(
            f,
            c"BT /F%d %.3f Tf %.6f 0 0 -1 0 0 Tm %d Tr "
                .as_ptr()
                .cast_mut(),
            font,
            size,
            (width / fmax(0.01f64, normal)),
            (if ((outlined as i32) != 0) { 3 } else { 0 })
        );
        pdf_string(null_mut::<c_void>(), f, buf, n);
        stream_text(c" Tj ET\n".as_ptr().cast_mut(), f);
    }
    if (unicode as i32) != 0 && !glyphs {
        stream_text(c"EMC\n".as_ptr().cast_mut(), f);
    }
    if (*s).font.underline {
        stream_format!(
            f,
            c"0 %.3f %.3f %.3f re f\n".as_ptr().cast_mut(),
            (size * 0.12f64),
            width,
            (size * 0.055f64)
        );
    }
    stream_text(c"Q\n".as_ptr().cast_mut(), f);
    free(buf as *mut c_void);
    return true;
}

unsafe fn image_stream(
    f: *mut c_void,
    png: *mut u8,
    bytes: usize,
    w: i32,
    h: i32,
    mask: i32,
) -> bool {
    if (bytes < 33usize
        || (*png.offset(24isize) as i32) != 8
        || (*png.offset(25isize) as i32) != 2
        || (*png.offset(28isize) as i32) != 0)
    {
        return false;
    }
    let mut payload: usize = 0usize;
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                if pass != 0 {
                    fprintf(f, c"<< /Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceRGB /BitsPerComponent 8 ".as_ptr().cast_mut(), w, h);
                    if mask != 0 {
                        fprintf(f, c"/SMask %d 0 R ".as_ptr().cast_mut(), mask);
                    }
                    fprintf(f, c"/Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns %d /Colors 3 /BitsPerComponent 8 >> /Length %zu >>\nstream\n".as_ptr().cast_mut(), w, payload);
                }
                {
                    let mut pos: usize = 8usize;
                    while pos + 12usize <= bytes {
                        let q: *mut u8 = png.offset(pos as isize);
                        let size: usize = (((((*q.offset(0isize) as usize) << 24)
                            | ((*q.offset(1isize) as usize) << 16))
                            | ((*q.offset(2isize) as usize) << 8))
                            | (*q.offset(3isize) as usize));
                        if size > bytes - pos - 12usize {
                            return false;
                        }
                        if memcmp(
                            q.offset(4isize) as *mut c_void,
                            c"IDAT".as_ptr().cast_mut() as *mut c_void,
                            4usize,
                        ) == 0
                        {
                            if pass == 0 {
                                payload += size;
                            } else if fwrite(q.offset(8isize) as *mut c_void, 1usize, size, f)
                                != size
                            {
                                return false;
                            }
                        }
                        pos += size + 12usize;
                    }
                }
            }
            pass += 1;
        }
    }
    fputs(c"\nendstream\nendobj\n".as_ptr().cast_mut(), f);
    return payload != 0 && ferror(f) == 0 && _ftelli64(f) < 512i64 * 1024i64 * 1024i64;
}

unsafe fn embed_image(d: *mut Pdf, pixels: *mut u8, w: i32, h: i32, alpha: bool) -> i32 {
    let bytes: usize = (w as usize) * (h as usize);
    let mut hash: u64 = 14695981039346656037u64;
    {
        let mut i: usize = 0usize;
        while i < 4usize * bytes {
            hash = (hash ^ (*pixels.offset(i as isize) as u64)) * 1099511628211u64;
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*d).nimages {
            {
                let im: *mut PdfImage = (&raw mut (*d).images as *mut PdfImage).offset(i as isize);
                if (*im).hash == hash && (*im).w == w && (*im).h == h {
                    return i;
                }
            }
            i += 1;
        }
    }
    if (*d).nimages >= IMAGE_LIMIT {
        return -1i32;
    }
    let mut mask: i32 = 0;
    if alpha {
        mask = next_obj(d);
        if mask == 0 || mask >= OBJECT_LIMIT {
            return -1i32;
        }
        let s: *mut PdfStream = (calloc(1usize, size_of::<PdfStream>()) as *mut PdfStream);
        if s.is_null() {
            return -1i32;
        }
        (*s).out = (*d).file;
        (*s).length_id = mask + 1;
        fprintf((*d).file, c"<< /Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceGray /BitsPerComponent 8 ".as_ptr().cast_mut(), w, h);
        let mut part: [u8; 4096] = [0; 4096];
        {
            let mut i: usize = 0usize;
            while !(*s).failed && i < bytes {
                let n: usize = if bytes - i < size_of::<[u8; 4096]>() {
                    (bytes - i)
                } else {
                    size_of::<[u8; 4096]>()
                };
                {
                    let mut j: usize = 0usize;
                    while j < n {
                        (*(&raw mut part as *mut u8).offset(j as isize)) =
                            *pixels.offset((4usize * (i + j) + 3usize) as isize);
                        j += 1;
                    }
                }
                stream_data(s, (&raw mut part as *mut u8) as *mut c_void, n);
                i += n;
            }
        }
        let ok: bool = finish_stream(d, s);
        free(s as *mut c_void);
        if !ok {
            return -1i32;
        }
    }
    let obj: i32 = next_obj(d);
    if obj == 0 {
        return -1i32;
    }
    let s: *mut IStream = bitmap_png((*d).factory, pixels, w as u32, h as u32, false);
    let mut stat: tagSTATSTG = zeroed::<tagSTATSTG>();
    let mut memory: *mut c_void = null_mut::<c_void>();
    let mut ok: bool = (!s.is_null()
        && transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream, *mut tagSTATSTG, u32) -> i32>(
            (*(*s).lpVtbl).Stat,
        )(s, &raw mut stat, STATFLAG_NONAME as u32)
            >= 0
        && GetHGlobalFromStream(s, &raw mut memory) >= 0);
    let data: *mut u8 = ((if (ok as i32) != 0 {
        GlobalLock(memory)
    } else {
        null_mut::<c_void>()
    }) as *mut u8);
    if !data.is_null() {
        ok = image_stream((*d).file, data, stat.cbSize.QuadPart as usize, w, h, mask);
        GlobalUnlock(memory);
    } else {
        ok = false;
    }
    if !s.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IStream) -> u32>((*(*s).lpVtbl).Release)(
            s,
        );
    }
    if !ok {
        return -1i32;
    }
    (*(&raw mut (*d).images as *mut PdfImage).offset((*d).nimages as isize)) = PdfImage {
        hash: hash,
        obj: obj,
        w: w,
        h: h,
    };
    return {
        let place = &raw mut (*d).nimages;
        let old = *place;
        *place += 1;
        old
    };
}

unsafe fn bitmap_record(p: *mut PdfPage, rec: *mut tagENHMETARECORD) -> bool {
    let alpha: bool = (*rec).iType == 114u32;
    let a: *mut tagEMRALPHABLEND = rec as *mut tagEMRALPHABLEND;
    let b: *mut tagEMRSTRETCHDIBITS = rec as *mut tagEMRSTRETCHDIBITS;
    if !(*p).scan_images {
        if (*p).next >= (*p).nraster {
            return false;
        }
        let index: i32 = *(*p).raster.offset({
            let place = &raw mut (*p).next;
            let old = *place;
            *place += 1;
            old
        } as isize);
        if !clipping(p) {
            return true;
        }
        let from: V = point_pdf(&raw mut (*p).state, (*a).xDest as f64, (*a).yDest as f64);
        let to: V = point_pdf(
            &raw mut (*p).state,
            ((*a).xDest
                + (if (alpha as i32) != 0 {
                    (*a).cxDest
                } else {
                    (*b).cxDest
                })) as f64,
            ((*a).yDest
                + (if (alpha as i32) != 0 {
                    (*a).cyDest
                } else {
                    (*b).cyDest
                })) as f64,
        );
        stream_format!(
            (&raw mut (*p).stream),
            c"q %.2f 0 0 %.2f %.2f %.2f cm /Im%d Do Q\n"
                .as_ptr()
                .cast_mut(),
            ((to).x - (from).x),
            ((from).y - (to).y),
            (from).x,
            (to).y,
            (index + 1)
        );
        return true;
    }
    let info: u32 = if (alpha as i32) != 0 {
        (*a).offBmiSrc
    } else {
        (*b).offBmiSrc
    };
    let bits: u32 = if (alpha as i32) != 0 {
        (*a).offBitsSrc
    } else {
        (*b).offBitsSrc
    };
    if ((info as usize) + size_of::<tagBITMAPINFOHEADER>() > ((*rec).nSize as usize)
        || bits >= (*rec).nSize
        || (*p).nraster >= 2048 * 2)
    {
        return false;
    }
    let bi: *mut tagBITMAPINFOHEADER =
        (rec as *mut u8).offset(info as isize) as *mut tagBITMAPINFOHEADER;
    let w: i32 = (*bi).biWidth;
    let h: i32 = abs((*bi).biHeight);
    if (w <= 0
        || h <= 0
        || w > 8192
        || h > 8192
        || (((*bi).biBitCount as i32) != 32 && ((*bi).biBitCount as i32) != 24))
    {
        return false;
    }
    let bpp: i32 = ((*bi).biBitCount as i32) / 8;
    let stride: i32 = (w * bpp + 3) & (!3);
    if (stride as usize) * (h as usize) + (bits as usize) > ((*rec).nSize as usize) {
        return false;
    }
    let pixels: *mut u8 = malloc((w as usize) * (h as usize) * 4usize) as *mut u8;
    if pixels.is_null() {
        return false;
    }
    let mut transparent: bool = false;
    {
        let mut y: i32 = 0;
        while y < h {
            {
                let mut src: *mut u8 = (rec as *mut u8).offset(bits as isize).offset(
                    ((stride * (if (*bi).biHeight < 0 { y } else { (h - y - 1) })) as isize),
                );
                let mut dst: *mut u8 =
                    pixels.offset(((y as usize) * (w as usize) * 4usize) as isize);
                {
                    let mut x: i32 = 0;
                    while x < w {
                        {
                            let opacity: i32 = if (alpha as i32) != 0 && bpp == 4 {
                                (*src.offset(3isize) as i32)
                            } else {
                                255
                            };
                            if opacity != 255 {
                                transparent = true;
                            }
                            {
                                let mut j: i32 = 0;
                                while j < 3 {
                                    (*dst.offset(j as isize)) = (if opacity != 0 {
                                        ((clamp(
                                            (((*src.offset(j as isize) as i32) * 255 + opacity / 2)
                                                / opacity)
                                                as f64,
                                            0.0f64,
                                            255.0f64,
                                        ) as u8) as i32)
                                    } else {
                                        0
                                    })
                                        as u8;
                                    j += 1;
                                }
                            }
                            (*dst.offset(3isize)) = opacity as u8;
                        }
                        {
                            {
                                x += 1;
                                {
                                    let place = &raw mut src;
                                    *place = (*place).offset(bpp as isize);
                                    *place
                                }
                            };
                            {
                                let place = &raw mut dst;
                                *place = (*place).offset(4isize);
                                *place
                            }
                        };
                    }
                }
            }
            y += 1;
        }
    }
    let index: i32 = embed_image((*p).doc, pixels, w, h, transparent);
    free(pixels as *mut c_void);
    if index < 0 {
        return false;
    }
    (*(*p).raster.offset({
        let place = &raw mut (*p).nraster;
        let old = *place;
        *place += 1;
        old
    } as isize)) = index;
    (*(&raw mut (*p).referenced as *mut bool).offset(index as isize)) = true;
    return true;
}

unsafe fn object_record(p: *mut PdfPage, rec: *mut tagENHMETARECORD) -> bool {
    let s: *mut PdfState = &raw mut (*p).state;
    let key: u32 = *(&raw mut (*rec).dParm as *mut u32).offset(0isize);
    if (*rec).iType == 37u32 && (key & 2147483648u32) != 0 {
        let stock: u32 = key & 2147483647u32;
        if stock <= 5u32 || stock == 18u32 {
            let shade: u8 = (if stock == 4u32 {
                0
            } else {
                (if stock == 3u32 {
                    64
                } else {
                    (if stock == 2u32 {
                        128
                    } else {
                        (if stock == 1u32 { 192 } else { 255 })
                    })
                })
            }) as u8;
            (*s).brush = PdfBrush {
                color: ((((shade as i32) | (((shade as u16) as i32) << 8)) as u32)
                    | ((shade as u32) << 16)),
                none: stock == 5u32,
            };
        } else if stock <= 8u32 || stock == 19u32 {
            (*s).pen = PdfPen {
                color: (if stock == 6u32 {
                    ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16))
                } else {
                    0u32
                }),
                width: 1.0f64,
                style: if stock == 8u32 { 5 } else { 0 },
                ..zeroed()
            };
        } else {
            (*s).font = PdfFont {
                size: 12,
                ..zeroed()
            };
        }
        return true;
    }
    if key >= (*p).handles {
        return false;
    }
    let o: *mut PdfObject = (*p).objects.offset(key as isize);
    'cases1: {
        match (*rec).iType {
            38 => {
                let pen: *mut tagLOGPEN = &raw mut (*(rec as *mut tagEMRCREATEPEN)).lopn;
                (*o).type_ = 1;
                (*o).anon.pen = PdfPen {
                    color: (*pen).lopnColor,
                    width: fmax(0.4f64, (*pen).lopnWidth.x as f64),
                    style: ((*pen).lopnStyle & 15u32) as i32,
                    ..zeroed()
                };
                break 'cases1;
            }
            95 => {
                let pen: *mut tagEXTLOGPEN32 = &raw mut (*(rec as *mut tagEMREXTCREATEPEN)).elp;
                (*o).type_ = 1;
                (*o).anon.pen = PdfPen {
                    color: (*pen).elpColor,
                    width: (*pen).elpWidth as f64,
                    style: ((*pen).elpPenStyle & 15u32) as i32,
                    ..zeroed()
                };
                if ((*pen).elpNumEntries
                    > (((size_of::<[u32; 8]>() / size_of::<u32>()) as i32) as u32))
                {
                    return false;
                }
                (*o).anon.pen.n = (*pen).elpNumEntries as i32;
                {
                    let mut i: i32 = 0;
                    while i < (*o).anon.pen.n {
                        (*(&raw mut (*o).anon.pen.dash as *mut u32).offset(i as isize)) =
                            *(&raw mut (*pen).elpStyleEntry as *mut u32).offset(i as isize);
                        i += 1;
                    }
                }
                break 'cases1;
            }
            39 => {
                let brush: *mut tagLOGBRUSH32 =
                    &raw mut (*(rec as *mut tagEMRCREATEBRUSHINDIRECT)).lb;
                (*o).type_ = 2;
                (*o).anon.brush = PdfBrush {
                    color: (*brush).lbColor,
                    none: (*brush).lbStyle == 1u32,
                };
                break 'cases1;
            }
            82 => {
                let font: *mut tagLOGFONTW = &raw mut (*(rec as *mut tagEMREXTCREATEFONTINDIRECTW))
                    .elfw
                    .elfLogFont;
                (*o).type_ = 6;
                (*o).anon.font = PdfFont {
                    size: abs((*font).lfHeight),
                    angle: (*font).lfEscapement,
                    bold: (*font).lfWeight >= 600,
                    italic: ((*font).lfItalic as i32) != 0,
                    underline: ((*font).lfUnderline as i32) != 0,
                };
                break 'cases1;
            }
            37 => {
                if (*o).type_ == 1 {
                    (*s).pen = (*o).anon.pen;
                } else if (*o).type_ == 2 {
                    (*s).brush = (*o).anon.brush;
                } else if (*o).type_ == 6 {
                    (*s).font = (*o).anon.font;
                } else {
                    return false;
                }
            }
            40 => {
                (*o).type_ = 0;
            }
            _ => {}
        }
    }
    return true;
}

unsafe fn translate_record(p: *mut PdfPage, rec: *mut tagENHMETARECORD) -> bool {
    let s: *mut PdfState = &raw mut (*p).state;
    if (*p).scan_images {
        return (if (*rec).iType == 81u32 || (*rec).iType == 114u32 {
            (bitmap_record(p, rec) as i32)
        } else {
            1
        }) != 0;
    }
    if (*rec).iType != 54u32 && (*rec).iType != 27u32 {
        flush_lines(p);
    }
    'cases1: {
        match (*rec).iType {
            1 | 14 | 21 | 13 | 70 | 20 | 58 | 16 => {
                return true;
            }
            33 => {
                if (*p).depth >= MAX_CLIP_DEPTH {
                    return false;
                }
                (*(&raw mut (*p).stack as *mut PdfState).offset({
                    let place = &raw mut (*p).depth;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *s;
            }
            34 => {
                let n: i32 = *(&raw mut (*rec).dParm as *mut u32).offset(0isize) as i32;
                if n >= 0 || n < (-(*p).depth) {
                    return false;
                }
                (*p).depth += n;
                (*s) = *(&raw mut (*p).stack as *mut PdfState).offset((*p).depth as isize);
                break 'cases1;
            }
            38 | 95 | 39 | 82 | 37 | 40 => {
                return object_record(p, rec);
            }
            17 => {
                return (*(&raw mut (*rec).dParm as *mut u32).offset(0isize)) == 8u32
                    || (*(&raw mut (*rec).dParm as *mut u32).offset(0isize)) == 1u32;
            }
            10 | 12 | 9 | 11 => {
                let value: V = v(
                    (*(&raw mut (*rec).dParm as *mut u32).offset(0isize) as i32) as f64,
                    (*(&raw mut (*rec).dParm as *mut u32).offset(1isize) as i32) as f64,
                );
                if (*rec).iType == 10u32 {
                    (*s).window = value;
                } else if (*rec).iType == 12u32 {
                    (*s).origin = value;
                } else if value.x == 0.0 || value.y == 0.0 {
                    return false;
                } else if (*rec).iType == 9u32 {
                    (*s).extent = value;
                } else {
                    (*s).viewport = value;
                }
                break 'cases1;
            }
            30 => {
                let mut r: tagRECT = clip_rect(s, (*(rec as *mut tagEMREXCLUDECLIPRECT)).rclClip);
                IntersectRect(&raw mut (*s).clip, &raw mut (*s).clip, &raw mut r);
                break 'cases1;
            }
            75 => {
                let r: *mut tagEMREXTSELECTCLIPRGN = rec as *mut tagEMREXTSELECTCLIPRGN;
                if (*r).iMode != 5u32 && (*r).iMode != 1u32 {
                    return false;
                }
                let mut box_: tagRECT = tagRECT {
                    left: 0,
                    top: 0,
                    right: (*p).w,
                    bottom: (*p).h,
                };
                if (*r).cbRgnData != 0 {
                    let header: *mut _RGNDATAHEADER =
                        (&raw mut (*r).RgnData as *mut u8) as *mut _RGNDATAHEADER;
                    if (*header).nCount > 1u32 {
                        return false;
                    }
                    box_ = (*header).rcBound;
                }
                if (*r).iMode == 5u32 {
                    (*s).clip = box_;
                } else {
                    IntersectRect(&raw mut (*s).clip, &raw mut (*s).clip, &raw mut box_);
                }
                break 'cases1;
            }
            19 => {
                (*s).fill = *(&raw mut (*rec).dParm as *mut u32).offset(0isize) as i32;
            }
            18 => {
                (*s).mode = *(&raw mut (*rec).dParm as *mut u32).offset(0isize) as i32;
            }
            22 => {
                (*s).align = *(&raw mut (*rec).dParm as *mut u32).offset(0isize);
            }
            24 => {
                (*s).text = *(&raw mut (*rec).dParm as *mut u32).offset(0isize);
            }
            25 => {
                (*s).bg = *(&raw mut (*rec).dParm as *mut u32).offset(0isize);
            }
            84 => {
                return text_pdf(p, rec as *mut tagEMREXTTEXTOUTA);
            }
            43 | 42 => {
                rectangle_pdf(
                    p,
                    (*(rec as *mut tagEMRELLIPSE)).rclBox,
                    (*rec).iType == 42u32,
                );
            }
            27 => {
                (*s).pos = point_pdf(
                    s,
                    (*(&raw mut (*rec).dParm as *mut u32).offset(0isize) as i32) as f64,
                    (*(&raw mut (*rec).dParm as *mut u32).offset(1isize) as i32) as f64,
                );
            }
            54 => {
                line_to(p, (*(rec as *mut tagEMRLINETO)).ptl);
            }
            3 | 4 | 6 | 2 | 5 | 86 | 87 | 89 | 85 | 88 => {
                poly_pdf(p, rec);
            }
            76 => {
                let r: *mut tagEMRBITBLT = rec as *mut tagEMRBITBLT;
                if (*r).dwRop != 15728673u32 && (*r).dwRop != 16711778u32 && (*r).dwRop != 66u32 {
                    return false;
                }
                if clipping(p) {
                    let a: V = point_pdf(s, (*r).xDest as f64, (*r).yDest as f64);
                    let b: V = point_pdf(
                        s,
                        ((*r).xDest + (*r).cxDest) as f64,
                        ((*r).yDest + (*r).cyDest) as f64,
                    );
                    rgb(
                        &raw mut (*p).stream,
                        (if (*r).dwRop == 16711778u32 {
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16))
                        } else {
                            (if (*r).dwRop == 66u32 {
                                0u32
                            } else {
                                (*s).brush.color
                            })
                        }),
                        false,
                    );
                    stream_format!(
                        (&raw mut (*p).stream),
                        c"%.0f %.0f %.0f %.0f re f\n".as_ptr().cast_mut(),
                        (a).x,
                        (a).y,
                        ((b).x - (a).x),
                        ((b).y - (a).y)
                    );
                }
                break 'cases1;
            }
            81 | 114 => {
                return bitmap_record(p, rec);
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

unsafe extern "C" fn write_record(
    dc: *mut c_void,
    table: *mut tagHANDLETABLE,
    rec: *mut tagENHMETARECORD,
    handles: i32,
    user: i64,
) -> i32 {
    dc;
    table;
    handles;
    let p: *mut PdfPage = user as *mut PdfPage;
    if !translate_record(p, rec)
        || ((*p).stream.failed as i32) != 0
        || ferror((*(*p).doc).file) != 0
    {
        (*p).failed = true;
        return 0;
    }
    return 1;
}

unsafe fn write_page(p: *mut PdfPage, emf: *mut c_void, index: i32, b: PaperFrame) -> bool {
    let d: *mut Pdf = (*p).doc;
    let f: *mut c_void = (*d).file;
    let resources: i32 = (*d).n + 1;
    let contents: i32 = resources + 1;
    let length_id: i32 = resources + 2;
    let width: f64 = b.w * 72.0f64;
    let height: f64 = b.h * 72.0f64;
    if !object(d, index + 3) {
        return false;
    }
    fprintf(f, c"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.5f %.5f] /Resources %d 0 R /Contents %d 0 R >>\nendobj\n".as_ptr().cast_mut(), width, height, resources, contents);
    (*d).n = length_id;
    (*p).scan_images = true;
    if (EnumEnhMetaFile(
        null_mut::<c_void>(),
        emf,
        write_record as *mut c_void,
        p as *mut c_void,
        null_mut::<tagRECT>(),
    ) == 0
        || ((*p).failed as i32) != 0)
    {
        return false;
    }
    if !object(d, resources) {
        return false;
    }
    fputs(c"<< /Font << ".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while i < 4 {
            fprintf(f, c"/F%d %d 0 R ".as_ptr().cast_mut(), i + 1, (*d).font + i);
            i += 1;
        }
    }
    fputs(c">> ".as_ptr().cast_mut(), f);
    if (*p).nraster != 0 {
        fputs(c"/XObject << ".as_ptr().cast_mut(), f);
        {
            let mut i: i32 = 0;
            while i < (*d).nimages {
                if *(&raw mut (*p).referenced as *mut bool).offset(i as isize) {
                    fprintf(
                        f,
                        c"/Im%d %d 0 R ".as_ptr().cast_mut(),
                        i + 1,
                        (*(&raw mut (*d).images as *mut PdfImage).offset(i as isize)).obj,
                    );
                }
                i += 1;
            }
        }
        fputs(c">> ".as_ptr().cast_mut(), f);
    }
    fputs(c">>\nendobj\n".as_ptr().cast_mut(), f);
    if !object(d, contents) {
        return false;
    }
    fputs(c"<< ".as_ptr().cast_mut(), f);
    let content: *mut PdfStream = &raw mut (*p).stream;
    (*content).length_id = length_id;
    stream_format!(
        content,
        c"q %.9f 0 0 %.9f 0 %.5f cm 1 j 1 J\n".as_ptr().cast_mut(),
        (width / ((*p).w as f64)),
        ((-height) / ((*p).h as f64)),
        height
    );
    (*p).scan_images = false;
    if (!output_records(
        null_mut::<c_void>(),
        emf,
        null_mut::<tagRECT>(),
        (*d).style,
        write_record as *mut c_void,
        p as *mut c_void,
    ) || ((*p).failed as i32) != 0
        || (*p).next != (*p).nraster)
    {
        return false;
    }
    flush_lines(p);
    if (*p).clipped {
        stream_text(c"Q\n".as_ptr().cast_mut(), content);
    }
    stream_char(81, content);
    return finish_stream(d, content);
}

unsafe fn record_page(d: *mut Pdf, layout: *mut Json, s: *mut Json, index: i32) -> bool {
    if s.is_null()
        || get(s, c"items".as_ptr().cast_mut()).is_null()
        || (*get(s, c"items".as_ptr().cast_mut())).kind != ARRAY
        || count(get(s, c"items".as_ptr().cast_mut())) > 2048
    {
        return false;
    }
    let b: PaperFrame = sheet_frame(layout, s);
    let w: i32 = round(b.w * 102.0f64) as i32;
    let h: i32 = round(b.h * 102.0f64) as i32;
    let dc: *mut c_void = CreateEnhMetaFileW(
        null_mut::<c_void>(),
        null_mut::<u16>(),
        null_mut::<tagRECT>(),
        null_mut::<u16>(),
    );
    if dc.is_null() {
        return false;
    }
    let mut ok: bool = draw_page(
        dc,
        layout,
        s,
        tagRECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        null_mut::<Json>(),
    );
    let emf: *mut c_void = CloseEnhMetaFile(dc);
    if emf.is_null() {
        return false;
    }
    let mut header: tagENHMETAHEADER = zeroed::<tagENHMETAHEADER>();
    ok = ((ok as i32) != 0
        && GetEnhMetaFileHeader(emf, (size_of::<tagENHMETAHEADER>() as u32), &raw mut header) != 0
        && header.nBytes < 128u32 * 1024u32 * 1024u32);
    if ok {
        let p: *mut PdfPage = (calloc(1usize, size_of::<PdfPage>()) as *mut PdfPage);
        if !p.is_null() {
            (*p).w = w;
            (*p).h = h;
            (*p).doc = d;
            (*p).stream.out = (*d).file;
            (*p).handles = header.nHandles as u32;
            (*p).objects =
                (calloc((*p).handles as usize, size_of::<PdfObject>()) as *mut PdfObject);
            (*p).raster = (calloc((2048 * 2) as usize, size_of::<i32>()) as *mut i32);
            (*p).measure = CreateCompatibleDC(null_mut::<c_void>());
            (*p).state = PdfState {
                extent: V {
                    x: 1.0f64,
                    y: 1.0f64,
                },
                viewport: V {
                    x: 1.0f64,
                    y: 1.0f64,
                },
                pen: PdfPen {
                    color: 0u32,
                    width: 1.0f64,
                    style: 0,
                    ..zeroed()
                },
                brush: PdfBrush {
                    color: ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                        | ((255u8 as u32) << 16)),
                    ..zeroed()
                },
                font: PdfFont {
                    size: 12,
                    ..zeroed()
                },
                bg: ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                    | ((255u8 as u32) << 16)),
                mode: 2,
                fill: 1,
                clip: tagRECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
                ..zeroed()
            };
            ok = !(*p).objects.is_null()
                && !(*p).raster.is_null()
                && !(*p).measure.is_null()
                && (write_page(p, emf, index, b) as i32) != 0;
            if !(*p).measure.is_null() {
                DeleteDC((*p).measure);
            }
            free((*p).raster as *mut c_void);
            free((*p).objects as *mut c_void);
            free(p as *mut c_void);
        } else {
            ok = false;
        }
    }
    DeleteEnhMetaFile(emf);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn write_layout_pdf(
    f: *mut c_void,
    layout: *mut Json,
    order: *mut i32,
    n: i32,
) -> bool {
    return write_styled_pdf(f, layout, order, n, zeroed::<SheetStyle>());
}

#[no_mangle]
pub unsafe extern "C" fn write_styled_pdf(
    f: *mut c_void,
    layout: *mut Json,
    order: *mut i32,
    n: i32,
    style: SheetStyle,
) -> bool {
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    if f.is_null()
        || a.is_null()
        || (*a).kind != ARRAY
        || n <= 0
        || n > 128
        || count(get(layout, c"master".as_ptr().cast_mut())) > 2048
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if at(
                a,
                if !order.is_null() {
                    (*order.offset(i as isize))
                } else {
                    i
                },
            )
            .is_null()
            {
                return false;
            }
            i += 1;
        }
    }
    let d: *mut Pdf = (calloc(1usize, size_of::<Pdf>()) as *mut Pdf);
    if !d.is_null() {
        (*d).style = style;
    }
    if d.is_null() {
        return false;
    }
    let init: i32 = CoInitializeEx(null_mut::<c_void>(), COINIT_APARTMENTTHREADED as u32);
    (*d).file = f;
    (*d).font = 3 + n;
    (*d).info = (*d).font + 4;
    fputs(c"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".as_ptr().cast_mut(), f);
    let mut ok: bool = (CoCreateInstance(
        &raw mut CLSID_WICImagingFactory2,
        null_mut::<IUnknown>(),
        CLSCTX_INPROC_SERVER as u32,
        &raw mut IID_IWICImagingFactory,
        &raw mut (*d).factory as *mut *mut c_void,
    ) >= 0
        && (object(d, 1) as i32) != 0);
    if ok {
        fputs(
            c"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n"
                .as_ptr()
                .cast_mut(),
            f,
        );
        ok = object(d, 2);
        fprintf(
            f,
            c"<< /Type /Pages /Count %d /Kids [".as_ptr().cast_mut(),
            n,
        );
        {
            let mut i: i32 = 0;
            while i < n {
                fprintf(f, c"%d 0 R ".as_ptr().cast_mut(), i + 3);
                i += 1;
            }
        }
        fputs(c"] >>\nendobj\n".as_ptr().cast_mut(), f);
        (*d).n = (*d).info;
    }
    {
        let mut i: i32 = 0;
        while ((ok as i32) != 0 && i < n) {
            ok = record_page(
                d,
                layout,
                at(
                    a,
                    if !order.is_null() {
                        (*order.offset(i as isize))
                    } else {
                        i
                    },
                ),
                i,
            );
            i += 1;
        }
    }
    if ok {
        ok = finish_pdf(d, layout);
    }
    if !(*d).factory.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut IWICImagingFactory) -> u32>(
            (*(*(*d).factory).lpVtbl).Release,
        )((*d).factory);
    }
    if init >= 0 {
        CoUninitialize();
    }
    free(d as *mut c_void);
    return ok;
}
