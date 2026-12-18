//! A small lossless WebP (VP8L) encoder with optional color rounding.
//!
//! Images arrive in strips so that large exports never need a second full copy.
//! The first pass counts symbols and the second writes them, which means a row
//! source is read twice and must return the same pixels both times. All of the
//! compression is safe Rust. Only the adapters at the end of this file touch the
//! C stream, the row callback and caller pixel memory.

use crate::{ferror, fseek, ftell, fwrite, image_strip, PixelRows};
use std::ffi::c_void;
use std::slice;

const SYMBOLS: usize = 280;
const MAX_SIDE: i32 = 16384;
const MAX_RUN: usize = 4096;
const MAX_CODE: usize = 15;
const HEADER: &[u8; 21] = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0/";

/// Destination of an encoded image. Every failure is final for the image.
trait Output {
    fn write(&mut self, bytes: &[u8]) -> bool;
    /// Distance from the start of the file, if it is known.
    fn position(&mut self) -> Option<u32>;
    fn seek(&mut self, position: u32) -> bool;
    /// Return to the end of the file and confirm that nothing was lost.
    fn finish(&mut self) -> bool;
}

/// Strips of BGRA pixels, top down, four bytes each and without row padding.
pub(crate) trait RowSource {
    fn rows(&mut self, first: usize, count: usize) -> Option<&[u8]>;
}

/// Packs codes from the lowest bit up and hands the file whole blocks.
struct Bits<'a, O> {
    file: &'a mut O,
    pending: u32,
    n: u32,
    failed: bool,
    buffer: [u8; 4096],
    used: usize,
}

impl<'a, O: Output> Bits<'a, O> {
    fn new(file: &'a mut O) -> Self {
        Bits {
            file,
            pending: 0,
            n: 0,
            failed: false,
            buffer: [0; 4096],
            used: 0,
        }
    }

    fn flush(&mut self) {
        if !self.failed && self.used != 0 && !self.file.write(&self.buffer[..self.used]) {
            self.failed = true;
        }
        self.used = 0;
    }

    /// At most 24 bits fit beside the incomplete byte that may be waiting.
    #[inline]
    fn put(&mut self, value: u32, n: u32) {
        self.pending |= value << self.n;
        self.n += n;
        while self.n >= 8 {
            if self.used >= self.buffer.len() {
                self.flush();
            }
            self.buffer[self.used] = self.pending as u8;
            self.used += 1;
            self.pending >>= 8;
            self.n -= 8;
        }
    }

    /// A prefix code with a single eight bit symbol, which then costs no bits.
    fn one_symbol(&mut self, symbol: u32) {
        self.put(5, 3);
        self.put(symbol, 8);
    }

    fn write_codes(&mut self, tree: &mut Tree, n: usize) {
        let mut used = (0..n).filter(|&i| tree.freq[i] != 0);
        let only = used.next().unwrap_or(0);
        if used.next().is_none() {
            self.one_symbol(only as u32);
            return;
        }
        tree.build_codes(n);
        self.put(0, 1);
        self.put(15, 4);
        for i in 0..19 {
            self.put(if i < 2 || i == 8 { 0 } else { 4 }, 3);
        }
        self.put(0, 1);
        for &length in &tree.length[..n] {
            self.put(reverse_bits(length, 4), 4);
        }
    }

    /// Pad the last byte, then write the block that is still waiting.
    fn finish(mut self) -> bool {
        if self.n != 0 {
            self.put(0, 8 - self.n);
        }
        self.flush();
        !self.failed
    }
}

/// Reverse the lowest `n` bits. Codes have from 1 to 15 bits.
fn reverse_bits(x: u32, n: u32) -> u32 {
    x.reverse_bits() >> (32 - n)
}

#[derive(Copy, Clone)]
struct Tree {
    freq: [u32; SYMBOLS],
    code: [u32; SYMBOLS],
    length: [u32; SYMBOLS],
}

impl Tree {
    const EMPTY: Tree = Tree {
        freq: [0; SYMBOLS],
        code: [0; SYMBOLS],
        length: [0; SYMBOLS],
    };

    /// Form complete canonical prefix codes. Raising the minimum leaf weight
    /// only when necessary keeps all code lengths within the 15 bit limit.
    fn build_codes(&mut self, n: usize) {
        let mut least = 1;
        while self.measure(n, least) > MAX_CODE as u32 {
            least *= 2;
        }
        let mut next = 0;
        for length in 1..=MAX_CODE as u32 {
            for i in 0..n {
                if self.length[i] == length {
                    self.code[i] = reverse_bits(next, length);
                    next += 1;
                }
            }
            next <<= 1;
        }
    }

    /// Set the Huffman depth of each used symbol and return the longest.
    fn measure(&mut self, n: usize, least: u32) -> u32 {
        let mut weight = [0u32; 2 * SYMBOLS];
        let mut parent = [0usize; 2 * SYMBOLS];
        for (w, &freq) in weight.iter_mut().zip(&self.freq[..n]) {
            if freq != 0 {
                *w = freq.max(least);
            }
        }
        let mut end = n;
        while let Some((a, b)) = lightest_pair(&weight[..end]) {
            weight[end] = weight[a] + weight[b];
            weight[a] = 0;
            weight[b] = 0;
            parent[a] = end;
            parent[b] = end;
            end += 1;
        }
        let mut longest = 0;
        for i in 0..n {
            if self.freq[i] == 0 {
                continue;
            }
            let mut depth = 0;
            let mut j = i;
            while parent[j] > j {
                depth += 1;
                j = parent[j];
            }
            self.length[i] = depth;
            longest = longest.max(depth);
        }
        longest
    }
}

/// Find the two smallest nonzero weights. The order of ties is part of the
/// output format in practice: changing it changes the bytes of saved images.
fn lightest_pair(weight: &[u32]) -> Option<(usize, usize)> {
    let mut first: Option<(usize, u32)> = None;
    let mut second: Option<(usize, u32)> = None;
    for (i, &w) in weight.iter().enumerate() {
        if w == 0 {
            continue;
        }
        if first.is_none_or(|(_, least)| w < least) {
            second = first;
            first = Some((i, w));
        } else if second.is_none_or(|(_, least)| w < least) {
            second = Some((i, w));
        }
    }
    Some((first?.0, second?.0))
}

/// Receives the same symbols in each pass.
trait Symbols {
    fn symbol(&mut self, tree: usize, k: usize);
    fn extra(&mut self, value: u32, n: u32);
    fn ok(&self) -> bool;
}

struct Counter<'a>(&'a mut [Tree; 3]);

impl Symbols for Counter<'_> {
    #[inline]
    fn symbol(&mut self, tree: usize, k: usize) {
        self.0[tree].freq[k] += 1;
    }

    #[inline]
    fn extra(&mut self, _: u32, _: u32) {}

    fn ok(&self) -> bool {
        true
    }
}

struct Emitter<'a, 'b, O> {
    bits: &'a mut Bits<'b, O>,
    trees: &'a [Tree; 3],
}

impl<O: Output> Symbols for Emitter<'_, '_, O> {
    #[inline]
    fn symbol(&mut self, tree: usize, k: usize) {
        let tree = &self.trees[tree];
        if tree.freq[k] == 0 {
            // The row source changed between the passes.
            self.bits.failed = true;
        } else {
            self.bits.put(tree.code[k], tree.length[k]);
        }
    }

    #[inline]
    fn extra(&mut self, value: u32, n: u32) {
        self.bits.put(value, n);
    }

    fn ok(&self) -> bool {
        !self.bits.failed
    }
}

/// Count the pixels from `at` that repeat those `offset` places earlier.
#[inline]
fn match_run(p: &[u32], at: usize, offset: usize) -> usize {
    if at < offset {
        return 0;
    }
    let end = p.len().min(at + MAX_RUN);
    p[at..end]
        .iter()
        .zip(&p[at - offset..])
        .take_while(|(a, b)| a == b)
        .count()
}

fn encode_runs(out: &mut impl Symbols, p: &[u32], w: usize) {
    let mut i = 0;
    while i < p.len() {
        let left = match_run(p, i, 1);
        let above = match_run(p, i, w);
        let count = left.max(above);
        if count >= 4 {
            let value = (count - 1) as u32;
            let mut extra = 0;
            while value >> extra > 3 {
                extra += 1;
            }
            out.symbol(0, (256 + 2 * extra + (value >> extra)) as usize);
            out.extra(value & ((1 << extra) - 1), extra);
            out.extra((left > above) as u32, 1);
            i += count;
        } else {
            let [blue, green, red, _] = p[i].to_le_bytes();
            out.symbol(0, green as usize);
            out.symbol(1, red as usize);
            out.symbol(2, blue as usize);
            i += 1;
        }
    }
}

/// Nearest kept level of each channel value. Full quality keeps all 256.
fn levels(quality: u32) -> [u8; 256] {
    let delta = 100 - quality;
    let step = 1 + (delta * delta + delta * 20 + 150) / 300;
    let mut lut = [255; 256];
    for (i, level) in lut[..255].iter_mut().enumerate() {
        *level = ((i as u32 + step / 2) / step * step).min(255) as u8;
    }
    lut
}

/// Predict each pixel from the one at its left, or from the start of the line
/// above in the first column, then subtract green from red and blue. `above`
/// carries that first pixel from one strip to the next.
fn residuals(out: &mut [u32], data: &[u8], w: usize, lut: &[u8; 256], above: &mut [u8; 3]) {
    for (out, line) in out.chunks_exact_mut(w).zip(data.chunks_exact(w * 4)) {
        let mut prior = *above;
        *above = [0, 1, 2].map(|c| lut[line[c] as usize]);
        for (out, pixel) in out.iter_mut().zip(line.chunks_exact(4)) {
            let now = [
                lut[pixel[0] as usize],
                lut[pixel[1] as usize],
                lut[pixel[2] as usize],
            ];
            let green = now[1].wrapping_sub(prior[1]);
            let red = now[2].wrapping_sub(prior[2]).wrapping_sub(green);
            let blue = now[0].wrapping_sub(prior[0]).wrapping_sub(green);
            *out = u32::from_le_bytes([blue, green, red, 0]);
            prior = now;
        }
    }
}

/// One image to encode. `strip` is a line count, and `work` holds that many.
struct Image<'a, R> {
    source: &'a mut R,
    w: usize,
    h: usize,
    strip: usize,
    lut: [u8; 256],
    work: Vec<u32>,
}

impl<'a, R: RowSource> Image<'a, R> {
    fn new(source: &'a mut R, w: usize, h: usize, strip: usize, quality: u32) -> Option<Self> {
        let mut work = Vec::new();
        work.try_reserve_exact(w * strip).ok()?;
        work.resize(w * strip, 0);
        Some(Image {
            source,
            w,
            h,
            strip,
            lut: levels(quality),
            work,
        })
    }

    fn pass(&mut self, out: &mut impl Symbols) -> bool {
        let mut above = [0; 3];
        for row in (0..self.h).step_by(self.strip) {
            let count = self.strip.min(self.h - row);
            let Some(pixels) = self.source.rows(row, count) else {
                return false;
            };
            if pixels.len() != self.w * count * 4 {
                return false;
            }
            let work = &mut self.work[..self.w * count];
            residuals(work, pixels, self.w, &self.lut, &mut above);
            encode_runs(out, work, self.w);
            if !out.ok() {
                return false;
            }
        }
        true
    }
}

fn encode<O: Output, R: RowSource>(file: &mut O, mut image: Image<R>) -> bool {
    let mut trees = [Tree::EMPTY; 3];
    if !image.pass(&mut Counter(&mut trees)) || !file.write(HEADER) {
        return false;
    }
    let mut bits = Bits::new(file);
    bits.put(image.w as u32 - 1, 14);
    bits.put(image.h as u32 - 1, 14);
    bits.put(0, 4);
    // A predictor transform that uses the left pixel for the whole image.
    bits.put(1, 3);
    bits.put(7, 3);
    bits.put(0, 1);
    for symbol in [1, 0, 0, 255, 0] {
        bits.one_symbol(symbol);
    }
    // Then subtract green, with no further transform, color cache or code map.
    bits.put(5, 3);
    bits.put(0, 3);
    bits.write_codes(&mut trees[0], SYMBOLS);
    bits.write_codes(&mut trees[1], 256);
    bits.write_codes(&mut trees[2], 256);
    bits.one_symbol(0);
    // The distance code has two symbols: 0 is above and 1 is at the left.
    bits.put(3, 3);
    bits.put(0, 1);
    bits.put(1, 8);
    let mut emitter = Emitter {
        bits: &mut bits,
        trees: &trees,
    };
    if !image.pass(&mut emitter) || !bits.finish() {
        return false;
    }
    let Some(end) = file.position().filter(|&end| end >= 25) else {
        return false;
    };
    let payload = end - 20;
    let padding = payload & 1;
    let size = payload + padding + 12;
    (padding == 0 || file.write(&[0]))
        && file.seek(4)
        && file.write(&size.to_le_bytes())
        && file.seek(16)
        && file.write(&payload.to_le_bytes())
        && file.finish()
}

/// A C stream that is open for writing and is borrowed from the caller.
struct NativeFile(*mut c_void);

impl NativeFile {
    /// # Safety
    /// `file` must stay a valid stream for as long as the result is in use.
    unsafe fn new(file: *mut c_void) -> Self {
        NativeFile(file)
    }
}

impl Output for NativeFile {
    fn write(&mut self, bytes: &[u8]) -> bool {
        // SAFETY: `new` requires a valid stream, and fwrite only reads `bytes`.
        unsafe { fwrite(bytes.as_ptr().cast_mut().cast(), 1, bytes.len(), self.0) == bytes.len() }
    }

    fn position(&mut self) -> Option<u32> {
        // SAFETY: `new` requires a valid stream.
        unsafe { ftell(self.0) }.try_into().ok()
    }

    fn seek(&mut self, position: u32) -> bool {
        // SAFETY: `new` requires a valid stream.
        i32::try_from(position).is_ok_and(|at| unsafe { fseek(self.0, at, 0) } == 0)
    }

    fn finish(&mut self) -> bool {
        // SAFETY: `new` requires a valid stream.
        unsafe { fseek(self.0, 0, 2) == 0 && ferror(self.0) == 0 }
    }
}

/// Rows from a C callback. Each strip is valid until the next one is read.
pub(crate) struct NativeRows {
    height: usize,
    read: PixelRows,
    context: *mut c_void,
    stride: usize,
}

impl NativeRows {
    /// # Safety
    /// For lines within the image, `read` must accept `context` and return null
    /// or `stride` initialized bytes for each line. They must not change until
    /// the next call.
    pub(crate) unsafe fn new(
        read: PixelRows,
        context: *mut c_void,
        w: i32,
        h: i32,
    ) -> Option<Self> {
        if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
            return None;
        }
        Some(Self {
            read,
            context,
            stride: w as usize * 4,
            height: h as usize,
        })
    }
}

impl RowSource for NativeRows {
    fn rows(&mut self, first: usize, count: usize) -> Option<&[u8]> {
        if count == 0 || first.checked_add(count)? > self.height {
            return None;
        }
        let bytes = self.stride.checked_mul(count)?;
        // SAFETY: `new` sets the contract of the callback. The borrow of `self`
        // ends the slice before another call can replace the pixels.
        unsafe {
            let pixels = (self.read)(self.context, first as i32, count as i32);
            (!pixels.is_null()).then(|| slice::from_raw_parts(pixels, bytes))
        }
    }
}

pub(crate) struct MemoryRows<'a> {
    pixels: &'a [u8],
    stride: usize,
}

impl<'a> MemoryRows<'a> {
    pub(crate) fn new(pixels: &'a [u8], w: i32, h: i32) -> Option<Self> {
        if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
            return None;
        }
        let stride = w as usize * 4;
        (pixels.len() == stride * h as usize).then_some(Self { pixels, stride })
    }
}

impl RowSource for MemoryRows<'_> {
    fn rows(&mut self, first: usize, count: usize) -> Option<&[u8]> {
        if count == 0 {
            return None;
        }
        let start = first.checked_mul(self.stride)?;
        let end = first.checked_add(count)?.checked_mul(self.stride)?;
        self.pixels.get(start..end)
    }
}

fn valid_image(w: i32, h: i32, quality: i32) -> bool {
    (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h) && (10..=100).contains(&quality)
}

/// # Safety
/// `file` must be a valid stream. The image must satisfy `valid_image`.
pub(crate) unsafe fn encode_native(
    file: *mut c_void,
    source: &mut impl RowSource,
    w: i32,
    h: i32,
    quality: i32,
) -> bool {
    if file.is_null() || !valid_image(w, h, quality) {
        return false;
    }
    let strip = image_strip(w, h) as usize;
    Image::new(source, w as usize, h as usize, strip, quality as u32)
        .is_some_and(|image| encode(&mut NativeFile::new(file), image))
}

#[no_mangle]
pub unsafe extern "C" fn webp_rows(
    file: *mut c_void,
    w: i32,
    h: i32,
    quality: i32,
    read_rows: Option<PixelRows>,
    source: *mut c_void,
) -> bool {
    if file.is_null() || !valid_image(w, h, quality) {
        return false;
    }
    let Some(read) = read_rows else {
        return false;
    };
    let Some(mut rows) = NativeRows::new(read, source, w, h) else {
        return false;
    };
    encode_native(file, &mut rows, w, h, quality)
}

#[no_mangle]
pub unsafe extern "C" fn write_webp(
    file: *mut c_void,
    pixels: *mut u8,
    w: i32,
    h: i32,
    quality: i32,
) -> bool {
    if file.is_null() || pixels.is_null() || !valid_image(w, h, quality) {
        return false;
    }
    let stride = w as usize * 4;
    let mut rows = MemoryRows {
        pixels: slice::from_raw_parts(pixels, stride * h as usize),
        stride,
    };
    encode_native(file, &mut rows, w, h, quality)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    /// A file in memory that accepts a limited number of writes.
    struct Memory {
        bytes: Vec<u8>,
        at: usize,
        writes: usize,
    }

    impl Memory {
        fn new(writes: usize) -> Self {
            Memory {
                bytes: Vec::new(),
                at: 0,
                writes,
            }
        }
    }

    impl Output for Memory {
        fn write(&mut self, bytes: &[u8]) -> bool {
            if self.writes == 0 {
                return false;
            }
            self.writes -= 1;
            let end = self.at + bytes.len();
            self.bytes.resize(self.bytes.len().max(end), 0);
            self.bytes[self.at..end].copy_from_slice(bytes);
            self.at = end;
            true
        }

        fn position(&mut self) -> Option<u32> {
            self.at.try_into().ok()
        }

        fn seek(&mut self, position: u32) -> bool {
            self.at = position as usize;
            true
        }

        fn finish(&mut self) -> bool {
            self.at = self.bytes.len();
            true
        }
    }

    /// Flat areas, a ramp and noise exercise runs, literals and both matches.
    fn picture(w: usize, h: usize) -> Vec<u8> {
        let mut noise = 0x9E3779B9u32;
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let color = match (x / 16 + y / 8) % 4 {
                    0 => 0x00CC8844,
                    1 => (x * 0x030201 + y * 0x010103) as u32,
                    2 => noise,
                    _ => (y as u32 % 5) * 0x00112233,
                };
                pixels.extend(color.to_le_bytes());
            }
        }
        pixels
    }

    fn save(file: &mut Memory, source: &mut impl RowSource, w: i32, h: i32, quality: u32) -> bool {
        assert!(valid_image(w, h, quality as i32));
        let strip = image_strip(w, h) as usize;
        Image::new(source, w as usize, h as usize, strip, quality)
            .is_some_and(|image| encode(file, image))
    }

    fn compress(pixels: &[u8], w: i32, h: i32, quality: u32) -> Vec<u8> {
        let mut file = Memory::new(usize::MAX);
        let stride = w as usize * 4;
        assert!(save(
            &mut file,
            &mut MemoryRows { pixels, stride },
            w,
            h,
            quality
        ));
        file.bytes
    }

    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xCBF29CE484222325, |hash, &b| {
            (hash ^ u64::from(b)).wrapping_mul(0x100000001B3)
        })
    }

    // Recorded from the original encoder. Wide images take more than one strip.
    #[test]
    fn saved_bytes_match_the_original_encoder() {
        let tiny = compress(&[10, 20, 30, 0], 1, 1, 100);
        assert_eq!(tiny, GOLDEN_TINY);
        for (w, h, quality, size, hash) in GOLDEN {
            let bytes = compress(&picture(w as usize, h as usize), w, h, quality);
            assert_eq!((bytes.len(), fnv(&bytes)), (size, hash), "{w}x{h}");
            assert_eq!(bytes.len() % 2, 0);
            let riff = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            assert_eq!(riff as usize, bytes.len() - 8);
        }
    }

    #[test]
    fn code_lengths_stay_complete_and_within_the_limit() {
        // Fibonacci counts would need far more than 15 bits without the limit.
        let mut tree = Tree::EMPTY;
        let (mut a, mut b) = (1, 1);
        for i in 0..30 {
            tree.freq[i * 9] = a;
            (a, b) = (b, a + b);
        }
        assert!(tree.measure(SYMBOLS, 1) > MAX_CODE as u32);
        tree.build_codes(SYMBOLS);
        let used: Vec<usize> = (0..SYMBOLS).filter(|&i| tree.freq[i] != 0).collect();
        let space: u32 = used.iter().map(|&i| 1 << (15 - tree.length[i])).sum();
        assert_eq!(space, 1 << 15);
        for &i in &used {
            for &j in used.iter().filter(|&&j| j != i) {
                let mask = (1 << tree.length[i]) - 1;
                assert!(tree.length[j] < tree.length[i] || tree.code[j] & mask != tree.code[i]);
            }
        }
    }

    #[test]
    fn runs_stop_at_the_limit_and_the_end_of_the_strip() {
        let flat = vec![7; MAX_RUN + 10];
        assert_eq!(match_run(&flat, 0, 1), 0);
        assert_eq!(match_run(&flat, 1, 1), MAX_RUN);
        assert_eq!(match_run(&flat, 20, 20), MAX_RUN - 10);
        assert_eq!(match_run(&[1, 2, 1, 2, 3], 2, 2), 2);
    }

    /// Gives up at one call, and can change the picture for the second pass.
    struct Unsteady {
        rows: Vec<u8>,
        calls: usize,
        stop: usize,
        second: u8,
    }

    impl RowSource for Unsteady {
        fn rows(&mut self, _: usize, _: usize) -> Option<&[u8]> {
            self.calls += 1;
            if self.calls == 2 {
                self.rows.fill(self.second);
            }
            (self.calls != self.stop).then_some(&self.rows)
        }
    }

    #[test]
    fn missing_or_changed_rows_fail_the_save() {
        let run = |bytes, stop, second| {
            let mut source = Unsteady {
                rows: vec![9; bytes],
                calls: 0,
                stop,
                second,
            };
            save(&mut Memory::new(usize::MAX), &mut source, 8, 4, 100)
        };
        assert!(run(8 * 4 * 4, 0, 9));
        assert!(!run(8 * 4 * 4, 1, 9));
        assert!(!run(8 * 4 * 4, 2, 9));
        assert!(!run(8 * 4 * 4 - 4, 0, 9));
        // The second pass brings a color that the first one did not count.
        let mut source = Unsteady {
            rows: picture(8, 4),
            calls: 0,
            stop: 0,
            second: 77,
        };
        assert!(!save(&mut Memory::new(usize::MAX), &mut source, 8, 4, 100));
    }

    #[test]
    fn every_failed_write_fails_the_save() {
        let pixels = picture(64, 64);
        let mut needed = 0;
        loop {
            let mut source = MemoryRows {
                pixels: &pixels,
                stride: 256,
            };
            if save(&mut Memory::new(needed), &mut source, 64, 64, 100) {
                break;
            }
            needed += 1;
        }
        // The header and both sizes surround one or more blocks of codes.
        assert!((4..20).contains(&needed));
    }

    extern "C" {
        fn tmpfile() -> *mut c_void;
        fn fread(p: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
        fn fclose(file: *mut c_void) -> i32;
    }

    unsafe fn contents(file: *mut c_void) -> Vec<u8> {
        // A successful save leaves the stream at its end.
        let mut bytes = vec![0; ftell(file) as usize];
        assert_eq!(fseek(file, 0, 0), 0);
        let n = fread(bytes.as_mut_ptr().cast(), 1, bytes.len(), file);
        assert_eq!(n, bytes.len());
        fclose(file);
        bytes
    }

    unsafe extern "C" fn borrowed_rows(context: *mut c_void, y: i32, _: i32) -> *mut u8 {
        let pixels = &*context.cast::<Vec<u8>>();
        pixels[y as usize * 50 * 4..].as_ptr().cast_mut()
    }

    extern "C" fn no_rows(_: *mut c_void, _: i32, _: i32) -> *mut u8 {
        null_mut()
    }

    #[test]
    fn native_entry_points_write_the_same_file() {
        let mut pixels = picture(50, 40);
        let expected = compress(&pixels, 50, 40, 80);
        unsafe {
            let file = tmpfile();
            assert!(!file.is_null());
            assert!(write_webp(file, pixels.as_mut_ptr(), 50, 40, 80));
            assert_eq!(contents(file), expected);

            let file = tmpfile();
            assert!(!file.is_null());
            let source = (&raw mut pixels).cast();
            let read: Option<PixelRows> = Some(borrowed_rows);
            assert!(webp_rows(file, 50, 40, 80, read, source));
            assert_eq!(contents(file), expected);

            let file = tmpfile();
            assert!(!file.is_null());
            let p = pixels.as_mut_ptr();
            assert!(!webp_rows(file, 50, 40, 80, Some(no_rows), source));
            assert!(!webp_rows(file, 50, 40, 80, None, source));
            assert!(!webp_rows(null_mut(), 50, 40, 80, read, source));
            assert!(!write_webp(file, null_mut(), 50, 40, 80));
            assert!(!write_webp(null_mut(), p, 50, 40, 80));
            for (w, h, quality) in [
                (0, 40, 80),
                (50, -1, 80),
                (16385, 1, 80),
                (1, 16385, 80),
                (50, 40, 9),
                (50, 40, 101),
            ] {
                assert!(!write_webp(file, p, w, h, quality));
            }
            assert!(contents(file).is_empty());
        }
    }

    const GOLDEN_TINY: [u8; 42] = [
        82, 73, 70, 70, 34, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 76, 21, 0, 0, 0, 47, 0, 0, 0, 0,
        185, 6, 20, 160, 0, 253, 47, 64, 81, 138, 42, 212, 190, 0, 19, 0, 0,
    ];
    const GOLDEN: [(i32, i32, u32, usize, u64); 4] = [
        (97, 61, 100, 6048, 0xBB1AA16C06BD4434),
        (97, 61, 40, 4908, 0xAA95C144C23B5137),
        (1, 9, 92, 460, 0xC72D171060ACEC03),
        (16384, 130, 92, 2307784, 0xE36494F4DD28CEE3),
    ];
}
