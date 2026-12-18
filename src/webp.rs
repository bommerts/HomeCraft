use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Bits {
    pub file: *mut c_void,
    pub pending: u32,
    pub n: i32,
    pub failed: bool,
    pub buffer: [u8; 4096],
    pub used: usize,
}
unsafe fn flush_bits(b: *mut Bits) {
    if !(*b).failed
        && (*b).used != 0
        && fwrite(
            (&raw mut (*b).buffer as *mut u8) as *mut c_void,
            1usize,
            (*b).used,
            (*b).file,
        ) != (*b).used
    {
        (*b).failed = true;
    }
    (*b).used = 0usize;
}

unsafe fn bits(b: *mut Bits, value: u32, n: i32) {
    (*b).pending |= value << (*b).n;
    (*b).n += n;
    while (*b).n >= 8 {
        let mut pos: usize = (*b).used;
        if pos >= size_of::<[u8; 4096]>() {
            flush_bits(b);
            pos = 0usize;
        }
        (*(&raw mut (*b).buffer as *mut u8).offset(pos as isize)) = (*b).pending as u8;
        (*b).used = pos + 1usize;
        (*b).pending >>= 8;
        (*b).n -= 8;
    }
}

unsafe fn reverse_bits(mut x: u32, n: i32) -> u32 {
    let mut v0: u32 = 0u32;
    {
        let mut i: i32 = 0;
        while i < n {
            v0 = (v0 << 1) | (x & 1u32);
            {
                i += 1;
                x >>= 1
            };
        }
    }
    return v0;
}

unsafe fn one_symbol(b: *mut Bits, symbol: u32) {
    bits(b, 5u32, 3);
    bits(b, symbol, 8);
}

const SYMBOLS: i32 = 280;
#[repr(C)]
#[derive(Copy, Clone)]
struct Tree {
    pub freq: [u32; 280],
    pub code: [u32; 280],
    pub length: [i32; 280],
}
// Form complete canonical prefix codes. Raising the minimum leaf weight
// only when necessary keeps all code lengths within the 15 bit limit.

unsafe fn build_codes(t: *mut Tree, n: i32) {
    {
        let mut least: u32 = 1u32;
        'cycle1: loop {
            {
                let mut weight: [u32; 560] = [0; 560];
                let mut parent: [i32; 560] = [0; 560];
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if (*(&raw mut (*t).freq as *mut u32).offset(i as isize)) != 0 {
                            (*(&raw mut weight as *mut u32).offset(i as isize)) =
                                (if ((*(&raw mut (*t).freq as *mut u32).offset(i as isize)) < least)
                                {
                                    least
                                } else {
                                    (*(&raw mut (*t).freq as *mut u32).offset(i as isize))
                                });
                        }
                        i += 1;
                    }
                }
                let mut end: i32 = n;
                'cycle3: loop {
                    let mut a: i32 = -1i32;
                    let mut b: i32 = -1i32;
                    {
                        let mut i: i32 = 0;
                        'cycle4: while i < end {
                            {
                                if (*(&raw mut weight as *mut u32).offset(i as isize)) == 0 {
                                    {
                                        i += 1;
                                        continue 'cycle4;
                                    }
                                }
                                if (a < 0
                                    || (*(&raw mut weight as *mut u32).offset(i as isize))
                                        < (*(&raw mut weight as *mut u32).offset(a as isize)))
                                {
                                    b = a;
                                    a = i;
                                } else if (b < 0
                                    || (*(&raw mut weight as *mut u32).offset(i as isize))
                                        < (*(&raw mut weight as *mut u32).offset(b as isize)))
                                {
                                    b = i;
                                }
                            }
                            i += 1;
                        }
                    }
                    if b < 0 {
                        break 'cycle3;
                    }
                    (*(&raw mut weight as *mut u32).offset(end as isize)) =
                        (*(&raw mut weight as *mut u32).offset(a as isize))
                            + (*(&raw mut weight as *mut u32).offset(b as isize));
                    (*(&raw mut weight as *mut u32).offset(a as isize)) = {
                        let value = 0u32;
                        (*(&raw mut weight as *mut u32).offset(b as isize)) = value;
                        value
                    };
                    (*(&raw mut parent as *mut i32).offset(a as isize)) = {
                        let value = {
                            let place = &raw mut end;
                            let old = *place;
                            *place += 1;
                            old
                        };
                        (*(&raw mut parent as *mut i32).offset(b as isize)) = value;
                        value
                    };
                }
                let mut longest: i32 = 0;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < n {
                        {
                            if (*(&raw mut (*t).freq as *mut u32).offset(i as isize)) == 0 {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let mut depth: i32 = 0;
                            {
                                let mut j: i32 = i;
                                while (*(&raw mut parent as *mut i32).offset(j as isize)) > j {
                                    depth += 1;
                                    j = *(&raw mut parent as *mut i32).offset(j as isize);
                                }
                            }
                            (*(&raw mut (*t).length as *mut i32).offset(i as isize)) = depth;
                            if depth > longest {
                                longest = depth;
                            }
                        }
                        i += 1;
                    }
                }
                if longest <= 15 {
                    break 'cycle1;
                }
            }
            least *= 2u32;
        }
    }
    let mut k: u32 = 0u32;
    {
        let mut len: i32 = 1;
        while len <= 15 {
            {
                let mut i: i32 = 0;
                while i < n {
                    if (*(&raw mut (*t).length as *mut i32).offset(i as isize)) == len {
                        (*(&raw mut (*t).code as *mut u32).offset(i as isize)) = reverse_bits(
                            {
                                let place = &raw mut k;
                                let old = *place;
                                *place += 1;
                                old
                            },
                            len,
                        );
                    }
                    i += 1;
                }
            }
            {
                len += 1;
                k <<= 1
            };
        }
    }
}

unsafe fn write_codes(b: *mut Bits, t: *mut Tree, n: i32) {
    let mut only: i32 = 0;
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if (*(&raw mut (*t).freq as *mut u32).offset(i as isize)) != 0 {
                only = i;
                used += 1;
            }
            i += 1;
        }
    }
    if used <= 1 {
        one_symbol(b, only as u32);
        return;
    }
    build_codes(t, n);
    bits(b, 0u32, 1);
    bits(b, 15u32, 4);
    {
        let mut i: i32 = 0;
        while i < 19 {
            bits(b, ((if i < 2 || i == 8 { 0 } else { 4 }) as u32), 3);
            i += 1;
        }
    }
    bits(b, 0u32, 1);
    {
        let mut i: i32 = 0;
        while i < n {
            bits(
                b,
                reverse_bits(
                    *(&raw mut (*t).length as *mut i32).offset(i as isize) as u32,
                    4,
                ),
                4,
            );
            i += 1;
        }
    }
}

unsafe fn symbol(b: *mut Bits, t: *mut Tree, k: u32) {
    if b.is_null() {
        *(&raw mut (*t).freq as *mut u32).offset(k as isize) += 1;
    } else if (*(&raw mut (*t).freq as *mut u32).offset(k as isize)) == 0 {
        (*b).failed = true;
    } else {
        bits(
            b,
            *(&raw mut (*t).code as *mut u32).offset(k as isize),
            *(&raw mut (*t).length as *mut i32).offset(k as isize),
        );
    }
}

unsafe fn match_run(p: *mut u32, pos: i32, n: i32, offset: i32) -> i32 {
    if (pos < offset || (*p.offset(pos as isize)) != (*p.offset((pos - offset) as isize))) {
        return 0;
    }
    let last: i32 = if n - pos < 4096 { (n - pos) } else { 4096 };
    let mut i: i32 = 1;
    while (i < last
        && (*p.offset((pos + i) as isize)) == (*p.offset(((pos + i) - offset) as isize)))
    {
        i += 1;
    }
    return i;
}

unsafe fn encode_runs(b: *mut Bits, trees: *mut Tree, p: *mut u32, w: i32, n: i32) {
    {
        let mut i: i32 = 0;
        while i < n {
            let left: i32 = match_run(p, i, n, 1);
            let above: i32 = match_run(p, i, n, w);
            let count0: i32 = if left > above { left } else { above };
            if count0 >= 4 {
                let value: u32 = (count0 - 1) as u32;
                let mut extra: i32 = 0;
                while (value >> extra) > 3u32 {
                    extra += 1;
                }
                let code: u32 = ((2 * extra) as u32) + (value >> extra);
                symbol(b, trees, 256u32 + code);
                if !b.is_null() {
                    bits(b, value & ((1u32 << extra) - 1u32), extra);
                    bits(b, ((left > above) as i32) as u32, 1);
                }
                i += count0;
            } else {
                let pixel: u32 = *p.offset({
                    let place = &raw mut i;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                symbol(b, trees, (pixel >> 8) & 255u32);
                symbol(b, trees.offset(1isize), (pixel >> 16) & 255u32);
                symbol(b, trees.offset(2isize), pixel & 255u32);
            }
        }
    }
}

unsafe fn residuals(p: *mut u32, data: *mut u8, w: i32, n: i32, quality: i32, above: *mut u8) {
    let delta: i32 = 100 - quality;
    let step: i32 = 1 + (delta * delta + delta * 20 + 150) / 300;
    let mut lut: [i32; 256] = [0; 256];
    {
        let mut i: i32 = 0;
        while i < 256 {
            {
                let v0: i32 = ((i + step / 2) / step) * step;
                (*(&raw mut lut as *mut i32).offset(i as isize)) =
                    if v0 > 255 || i == 255 { 255 } else { v0 };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let prior: i32 = if (i % w) != 0 { (i - 1) } else { (i - w) };
                let src: *mut u8 = data.offset((i * 4) as isize);
                let pred: *mut u8 = if prior >= 0 {
                    data.offset((prior * 4) as isize)
                } else {
                    above
                };
                let g: i32 = (*(&raw mut lut as *mut i32).offset(*src.offset(1isize) as isize))
                    - (if !pred.is_null() {
                        (*(&raw mut lut as *mut i32).offset(*pred.offset(1isize) as isize))
                    } else {
                        0
                    });
                let r: i32 = (*(&raw mut lut as *mut i32).offset(*src.offset(2isize) as isize))
                    - (if !pred.is_null() {
                        (*(&raw mut lut as *mut i32).offset(*pred.offset(2isize) as isize))
                    } else {
                        0
                    })
                    - g;
                let blue: i32 = (*(&raw mut lut as *mut i32).offset(*src.offset(0isize) as isize))
                    - (if !pred.is_null() {
                        (*(&raw mut lut as *mut i32).offset(*pred.offset(0isize) as isize))
                    } else {
                        0
                    })
                    - g;
                (*p.offset(i as isize)) =
                    (((((r & 255) << 16) | ((g & 255) << 8)) | (blue & 255)) as u32);
            }
            i += 1;
        }
    }
}

unsafe fn webp_pass(
    b: *mut Bits,
    trees: *mut Tree,
    read_rows: *mut c_void,
    source: *mut c_void,
    w: i32,
    h: i32,
    quality: i32,
) -> bool {
    let lines: i32 = image_strip(w, h);
    let p: *mut u32 = (malloc(((w as usize) * (lines as usize) * size_of::<u32>())) as *mut u32);
    if p.is_null() {
        return false;
    }
    let mut last: [u8; 4] = [0; 4];
    let mut ok: bool = true;
    {
        let mut row: i32 = 0;
        'cycle1: while row < h {
            {
                let rows: i32 = if h - row < lines { (h - row) } else { lines };
                let pixels: *mut u8 = transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut c_void, i32, i32) -> *mut u8,
                >(read_rows)(source, row, rows);
                if pixels.is_null() {
                    ok = false;
                    break 'cycle1;
                }
                residuals(
                    p,
                    pixels,
                    w,
                    w * rows,
                    quality,
                    (if row != 0 {
                        (&raw mut last as *mut u8)
                    } else {
                        null_mut::<u8>()
                    }),
                );
                memcpy(
                    (&raw mut last as *mut u8) as *mut c_void,
                    pixels.offset((((rows - 1) as usize) * (w as usize) * 4usize) as isize)
                        as *mut c_void,
                    4usize,
                );
                encode_runs(b, trees, p, w, w * rows);
                if !b.is_null() && ((*b).failed as i32) != 0 {
                    ok = false;
                    break 'cycle1;
                }
            }
            row += lines;
        }
    }
    free(p as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn webp_rows(
    file: *mut c_void,
    w: i32,
    h: i32,
    quality: i32,
    read_rows: *mut c_void,
    source: *mut c_void,
) -> bool {
    if file.is_null()
        || read_rows.is_null()
        || w <= 0
        || w > 16384
        || h <= 0
        || h > 16384
        || quality < 10
        || quality > 100
    {
        return false;
    }
    let mut stream: Bits = Bits {
        file: file,
        ..zeroed()
    };
    let b: *mut Bits = &raw mut stream;
    let mut trees: [Tree; 3] = [zeroed::<Tree>(); 3];
    if !webp_pass(
        null_mut::<Bits>(),
        &raw mut trees as *mut Tree,
        read_rows,
        source,
        w,
        h,
        quality,
    ) {
        return false;
    }
    if fwrite(
        b"RIFF\x00\x00\x00\x00WEBPVP8L\x00\x00\x00\x00/\0".as_ptr() as *mut i8 as *mut c_void,
        1usize,
        21usize,
        file,
    ) != 21usize
    {
        return false;
    }
    bits(b, (w - 1) as u32, 14);
    bits(b, (h - 1) as u32, 14);
    bits(b, 0u32, 4);
    bits(b, 1u32, 3);
    bits(b, 7u32, 3);
    bits(b, 0u32, 1);
    one_symbol(b, 1u32);
    one_symbol(b, 0u32);
    one_symbol(b, 0u32);
    one_symbol(b, 255u32);
    one_symbol(b, 0u32);
    bits(b, 5u32, 3);
    bits(b, 0u32, 3);
    write_codes(b, &raw mut trees as *mut Tree, SYMBOLS);
    write_codes(b, (&raw mut trees as *mut Tree).offset(1isize), 256);
    write_codes(b, (&raw mut trees as *mut Tree).offset(2isize), 256);
    one_symbol(b, 0u32);
    bits(b, 3u32, 3);
    bits(b, 0u32, 1);
    bits(b, 1u32, 8);
    if !webp_pass(
        b,
        &raw mut trees as *mut Tree,
        read_rows,
        source,
        w,
        h,
        quality,
    ) {
        return false;
    }
    if (*b).n != 0 {
        bits(b, 0u32, 8 - (*b).n);
    }
    flush_bits(b);
    let end: i32 = ftell(file);
    if (end < 25 || ((*b).failed as i32) != 0) {
        return false;
    }
    let mut payload: u32 = (end as u32) - 20u32;
    let mut size: u32 = payload + (payload & 1u32) + 12u32;
    if (payload & 1u32) != 0 && fputc(0, file) == (-1i32) {
        return false;
    }
    return fseek(file, 4, 0) == 0
        && fwrite(&raw mut size as *mut c_void, 4usize, 1usize, file) == 1usize
        && fseek(file, 16, 0) == 0
        && fwrite(&raw mut payload as *mut c_void, 4usize, 1usize, file) == 1usize
        && fseek(file, 0, 2) == 0
        && ferror(file) == 0;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MemoryImage {
    pub pixels: *mut u8,
    pub w: i32,
}
unsafe extern "C" fn memory_rows(context: *mut c_void, y: i32, lines: i32) -> *mut u8 {
    lines;
    let img: *mut MemoryImage = context as *mut MemoryImage;
    return (*img)
        .pixels
        .offset(((y as usize) * ((*img).w as usize) * 4usize) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn write_webp(
    file: *mut c_void,
    pixels: *mut u8,
    w: i32,
    h: i32,
    quality: i32,
) -> bool {
    let mut img: MemoryImage = MemoryImage {
        pixels: pixels,
        w: w,
    };
    return !pixels.is_null()
        && (webp_rows(
            file,
            w,
            h,
            quality,
            memory_rows as *mut c_void,
            &raw mut img as *mut c_void,
        ) as i32)
            != 0;
}
