//! PDF construction uses owned page state, checked EMF records and bounded
//! blocks. Only the host stream, page recording and glyph outlines need FFI.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::ffi::CStr;

const OBJECT_LIMIT: i32 = 8192;
const IMAGE_LIMIT: usize = 2048;
const MAX_CLIP_DEPTH: usize = 64;
const BLOCK_BYTES: usize = 32768;
const HASH_SIZE: usize = 16384;
const MAX_STREAM: usize = 128 * 1024 * 1024;
const MAX_FILE: i64 = 512 * 1024 * 1024;

struct PdfImage {
    hash: u64,
    obj: i32,
    w: i32,
    h: i32,
}

struct Pdf<'a> {
    file: &'a NativeOutput,
    offsets: Vec<i64>,
    n: i32,
    font: i32,
    info: i32,
    factory: &'a Com<IWICImagingFactory>,
    images: Vec<PdfImage>,
    style: SheetStyle,
}

#[derive(Copy, Clone, Default)]
struct PdfPen {
    color: u32,
    width: f64,
    style: i32,
    n: usize,
    dash: [u32; 8],
}

#[derive(Copy, Clone, Default)]
struct PdfBrush {
    color: u32,
    none: bool,
}

#[derive(Copy, Clone, Default)]
struct PdfFont {
    size: i32,
    angle: i32,
    bold: bool,
    italic: bool,
    underline: bool,
}

#[derive(Copy, Clone, Default)]
enum PdfObject {
    #[default]
    Empty,
    Brush(PdfBrush),
    Pen(PdfPen),
    Font(PdfFont),
}

#[derive(Copy, Clone, Default)]
struct PdfState {
    origin: V,
    window: V,
    extent: V,
    viewport: V,
    pos: V,
    pen: PdfPen,
    brush: PdfBrush,
    font: PdfFont,
    text: u32,
    bg: u32,
    align: u32,
    mode: i32,
    fill: i32,
    clip: tagRECT,
}

/// Fixed Huffman blocks, with an independent 32 KiB dictionary per block.
/// Only checksum and partial-byte state carry over between blocks.
struct Deflater {
    bits: u32,
    count: u32,
    sum1: u32,
    sum2: u32,
    head: Vec<u16>,
    prev: Vec<u16>,
    encoded: Vec<u8>,
}

impl Deflater {
    fn new() -> Self {
        Self {
            bits: 0,
            count: 0,
            sum1: 1,
            sum2: 0,
            head: vec![0; HASH_SIZE],
            prev: vec![0; BLOCK_BYTES],
            encoded: Vec::with_capacity(2 * BLOCK_BYTES),
        }
    }

    fn bits(&mut self, code: u32, n: u32) {
        self.bits |= code << self.count;
        self.count += n;
        while self.count >= 8 {
            self.encoded.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    fn huffman(&mut self, code: u32, n: u32) {
        self.bits(code.reverse_bits() >> (32 - n), n);
    }

    fn literal(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.huffman(48 + symbol, 8),
            144..=255 => self.huffman(400 + symbol - 144, 9),
            256..=279 => self.huffman(symbol - 256, 7),
            _ => self.huffman(192 + symbol - 280, 8),
        }
    }

    fn repeat(&mut self, length: usize, distance: usize) {
        const LENGTHS: [usize; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        let k = LENGTHS.partition_point(|&min| min <= length) - 1;
        self.literal(257 + k as u32);
        if (8..28).contains(&k) {
            self.bits((length - LENGTHS[k]) as u32, k as u32 / 4 - 1);
        }
        let offset = distance as u32 - 1;
        if offset < 4 {
            self.huffman(offset, 5);
        } else {
            let extra = offset.ilog2() - 1;
            self.huffman(extra * 2 + (offset >> extra), 5);
            self.bits(offset & ((1 << extra) - 1), extra);
        }
    }

    fn remember(&mut self, data: &[u8], pos: usize) -> u16 {
        let key = ((data[pos] as usize * 251 + data[pos + 1] as usize) * 251
            + data[pos + 2] as usize)
            & (HASH_SIZE - 1);
        let prev = self.head[key];
        self.prev[pos] = prev;
        self.head[key] = (pos + 1) as u16;
        prev
    }

    fn block(&mut self, data: &[u8], last: bool) -> &[u8] {
        assert!(data.len() <= BLOCK_BYTES);
        self.encoded.clear();
        for &byte in data {
            self.sum1 = (self.sum1 + u32::from(byte)) % 65521;
            self.sum2 = (self.sum2 + self.sum1) % 65521;
        }
        self.bits(if last { 3 } else { 2 }, 3);
        self.head.fill(0);
        let mut pos = 0;
        while pos + 2 < data.len() {
            let mut candidate = self.remember(data, pos);
            let limit = (data.len() - pos).min(258);
            let mut best = 2;
            let mut distance = 0;
            for _ in 0..12 {
                if candidate == 0 {
                    break;
                }
                let at = usize::from(candidate) - 1;
                if data[at + best] == data[pos + best] {
                    let mut run = 0;
                    while run < limit && data[at + run] == data[pos + run] {
                        run += 1;
                    }
                    if run > best {
                        best = run;
                        distance = pos - at;
                        if best == limit {
                            break;
                        }
                    }
                }
                candidate = self.prev[at];
            }
            if distance == 0 {
                self.literal(u32::from(data[pos]));
                pos += 1;
            } else {
                self.repeat(best, distance);
                for index in pos + 1..(pos + best).min(data.len() - 2) {
                    self.remember(data, index);
                }
                pos += best;
            }
        }
        for &byte in &data[pos..] {
            self.literal(u32::from(byte));
        }
        self.literal(256);
        if last {
            if self.count != 0 {
                self.bits(0, 8 - self.count);
            }
            self.encoded
                .extend_from_slice(&(self.sum2 as u16).to_be_bytes());
            self.encoded
                .extend_from_slice(&(self.sum1 as u16).to_be_bytes());
        }
        &self.encoded
    }
}

struct PdfStream<'a> {
    out: &'a NativeOutput,
    length_id: i32,
    start: Option<i64>,
    total: usize,
    failed: bool,
    buffer: Vec<u8>,
    deflater: Option<Deflater>,
}

impl<'a> PdfStream<'a> {
    fn new(out: &'a NativeOutput, length_id: i32) -> Self {
        Self {
            out,
            length_id,
            start: None,
            total: 0,
            failed: false,
            buffer: Vec::with_capacity(BLOCK_BYTES),
            deflater: None,
        }
    }

    fn flush(&mut self, last: bool) {
        if self.failed {
            return;
        }
        if self.start.is_none() {
            let compressed = !last || self.buffer.len() >= 12288;
            let filter = if compressed {
                "/Filter /FlateDecode "
            } else {
                ""
            };
            self.out.print(format_args!(
                "/Length {} 0 R {filter}>>\nstream\n",
                self.length_id
            ));
            self.start = self.out.position();
            if self.start.is_none() {
                self.failed = true;
                return;
            }
            if compressed {
                self.out.bytes(&[120, 1]);
                self.deflater = Some(Deflater::new());
            }
        }
        match &mut self.deflater {
            Some(deflater) => self.out.bytes(deflater.block(&self.buffer, last)),
            None => self.out.bytes(&self.buffer),
        }
        self.buffer.clear();
        self.failed = !matches!((self.start, self.out.position()),
            (Some(start), Some(end)) if (start..=MAX_FILE).contains(&end));
    }

    fn bytes(&mut self, mut data: &[u8]) {
        if data.len() > MAX_STREAM - self.total {
            self.failed = true;
            return;
        }
        self.total += data.len();
        while !data.is_empty() && !self.failed {
            if self.buffer.len() == BLOCK_BYTES {
                self.flush(false);
                if self.failed {
                    return;
                }
            }
            let count = data.len().min(BLOCK_BYTES - self.buffer.len());
            self.buffer.extend_from_slice(&data[..count]);
            data = &data[count..];
        }
    }

    fn print(&mut self, args: std::fmt::Arguments<'_>) {
        if self.failed {
            return;
        }
        // Keep the 511-byte limit of the original line formatter.
        let line = args.to_string();
        if line.len() >= 512 {
            self.failed = true;
        } else {
            self.bytes(line.as_bytes());
        }
    }

    fn finish(&mut self, doc: &mut Pdf<'_>) -> bool {
        self.flush(true);
        let (Some(start), Some(end)) = (self.start, self.out.position()) else {
            return false;
        };
        let len = end - start;
        if self.failed || !(1..=MAX_STREAM as i64).contains(&len) {
            return false;
        }
        self.out.bytes(b"\nendstream\nendobj\n");
        if !doc.object(self.length_id) {
            return false;
        }
        self.out.print(format_args!("{len}\nendobj\n"));
        self.out.ok()
    }
}

struct PdfPage<'p, 'a> {
    doc: &'p mut Pdf<'a>,
    stream: PdfStream<'a>,
    objects: Vec<PdfObject>,
    state: PdfState,
    stack: Vec<PdfState>,
    w: i32,
    h: i32,
    last_clip: tagRECT,
    strokes: i32,
    clipped: bool,
    referenced: Vec<bool>,
    raster: Vec<usize>,
    next: usize,
    measure: MemoryDc,
}

fn encode_pdf_string(data: &[u8], mut write: impl FnMut(&[u8])) {
    let mut buffer = [0u8; 1024];
    buffer[0] = b'(';
    let mut used = 1;
    for &c in data {
        match c {
            b'(' | b')' | b'\\' => {
                buffer[used..used + 2].copy_from_slice(&[b'\\', c]);
                used += 2;
            }
            32..=126 => {
                buffer[used] = c;
                used += 1;
            }
            _ => {
                let octal = [
                    b'\\',
                    b'0' + (c >> 6),
                    b'0' + ((c >> 3) & 7),
                    b'0' + (c & 7),
                ];
                buffer[used..used + 4].copy_from_slice(&octal);
                used += 4;
            }
        }
        if used > buffer.len() - 5 {
            write(&buffer[..used]);
            used = 0;
        }
    }
    buffer[used] = b')';
    write(&buffer[..=used]);
}

fn title_string(f: &NativeOutput, title: &CStr) {
    let bytes = title.to_bytes();
    if bytes.len() < 1024
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b" -.,()/\\:_+".contains(b))
    {
        encode_pdf_string(bytes, |part| f.bytes(part));
    } else {
        let mut wide = [0; 1024];
        write_wide(&mut wide, title);
        f.bytes(b"<FEFF");
        for unit in wide.into_iter().take_while(|&ch| ch != 0) {
            f.print(format_args!("{unit:04x}"));
        }
        f.bytes(b">");
    }
}

impl Pdf<'_> {
    fn object(&mut self, index: i32) -> bool {
        if !(1..=OBJECT_LIMIT).contains(&index) || self.offsets[index as usize] != 0 {
            return false;
        }
        let Some(pos) = self.file.position().filter(|&n| n <= MAX_FILE) else {
            return false;
        };
        self.offsets[index as usize] = pos;
        self.n = self.n.max(index);
        self.file.print(format_args!("{index} 0 obj\n"));
        self.file.ok()
    }

    fn next_object(&mut self) -> Option<i32> {
        self.object(self.n + 1).then_some(self.n)
    }

    fn finish(&mut self, block: PlanRef<'_>) -> bool {
        let f = self.file;
        const FACES: [&str; 4] = [
            "Helvetica",
            "Helvetica-Bold",
            "Helvetica-Oblique",
            "Helvetica-BoldOblique",
        ];
        for (i, name) in FACES.iter().enumerate() {
            if !self.object(self.font + i as i32) {
                return false;
            }
            f.print(format_args!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>\nendobj\n"));
        }
        if !self.object(self.info) {
            return false;
        }
        let name = block.text(c"project");
        f.bytes(b"<< /Producer (Open Architect) /Title ");
        title_string(
            f,
            if name.is_empty() {
                c"Construction Sheets"
            } else {
                name
            },
        );
        let designer = block.text(c"designer");
        let author = if designer.is_empty() {
            block.text(c"company")
        } else {
            designer
        };
        if !author.is_empty() {
            f.bytes(b" /Author ");
            title_string(f, author);
        }
        let mut now = _SYSTEMTIME::default();
        // SAFETY: Windows initializes this caller-owned UTC timestamp.
        unsafe {
            GetSystemTime(&mut now);
        }
        f.print(format_args!(
            " /CreationDate (D:{:04}{:02}{:02}{:02}{:02}{:02}Z) >>\nendobj\n",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        ));
        let Some(xref) = f.position().filter(|&n| n <= MAX_FILE) else {
            return false;
        };
        let size = self.n as usize + 1;
        f.print(format_args!("xref\n0 {size}\n0000000000 65535 f\r\n"));
        for &pos in &self.offsets[1..size] {
            if pos <= 0 {
                return false;
            }
            f.print(format_args!("{pos:010} 00000 n\r\n"));
        }
        f.print(format_args!(
            "trailer\n<< /Size {size} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            self.info
        ));
        f.ok()
    }
}

fn rgb(f: &mut PdfStream<'_>, color: u32, stroke: bool) {
    let op = if stroke { "RG" } else { "rg" };
    match color {
        0 => f.print(format_args!("0 0 0 {op}\n")),
        0xffffff => f.print(format_args!("1 1 1 {op}\n")),
        _ => {
            let [r, g, b, _] = color.to_le_bytes().map(|x| f64::from(x) / 255.);
            f.print(format_args!("{r:.4} {g:.4} {b:.4} {op}\n"));
        }
    }
}

fn point_pdf(s: &PdfState, x: f64, y: f64) -> V {
    v(
        s.origin.x + ((x - s.window.x) * s.viewport.x) / s.extent.x,
        s.origin.y + ((y - s.window.y) * s.viewport.y) / s.extent.y,
    )
}

fn clip_rect(s: &PdfState, r: _RECTL) -> tagRECT {
    let lo = point_pdf(s, r.left as f64, r.top as f64);
    let hi = point_pdf(s, r.right as f64, r.bottom as f64);
    tagRECT {
        left: round(lo.x) as i32,
        top: round(lo.y) as i32,
        right: round(hi.x) as i32,
        bottom: round(hi.y) as i32,
    }
}

fn rect_size(r: tagRECT) -> (i64, i64) {
    (
        i64::from(r.right) - i64::from(r.left),
        i64::from(r.bottom) - i64::from(r.top),
    )
}

fn flush_lines(p: &mut PdfPage<'_, '_>) {
    if p.strokes != 0 {
        p.stream.bytes(b"S\n");
        p.strokes = 0;
    }
}

fn clipping(p: &mut PdfPage<'_, '_>) -> bool {
    let r = p.state.clip;
    let (width, height) = rect_size(r);
    if width <= 0 || height <= 0 {
        return false;
    }
    let prev = p.last_clip;
    if !p.clipped
        || (r.left, r.top, r.right, r.bottom) != (prev.left, prev.top, prev.right, prev.bottom)
    {
        flush_lines(p);
        if p.clipped {
            p.stream.bytes(b"Q\n");
        }
        p.stream.print(format_args!(
            "q {} {} {width} {height} re W n\n",
            r.left, r.top
        ));
        p.last_clip = r;
        p.clipped = true;
    }
    true
}

fn pen_style(p: &mut PdfPage<'_, '_>) {
    let pen = p.state.pen;
    let f = &mut p.stream;
    rgb(f, pen.color, true);
    let width = if p.doc.style.fine {
        pen.width.min(0.13 * 102.0 / 25.4)
    } else {
        pen.width
    };
    f.print(format_args!("{:.3} w ", width.max(0.35)));
    match pen.style {
        1 => f.bytes(b"[6 4] 0 d\n"),
        2 => f.bytes(b"[1 3] 0 d\n"),
        3 => f.bytes(b"[6 3 1 3] 0 d\n"),
        4 => f.bytes(b"[6 3 1 3 1 3] 0 d\n"),
        7 => {
            f.bytes(b"[");
            for length in pen.dash.iter().take(pen.n) {
                f.print(format_args!("{} ", (*length).max(1)));
            }
            f.bytes(b"] 0 d\n");
        }
        _ => f.bytes(b"[] 0 d\n"),
    }
}

fn begin_shape(p: &mut PdfPage<'_, '_>, closed: bool) -> bool {
    flush_lines(p);
    if !clipping(p) {
        return false;
    }
    let fill = closed && !p.state.brush.none;
    let stroke = p.state.pen.style != 5;
    if stroke {
        pen_style(p);
    }
    if fill {
        rgb(&mut p.stream, p.state.brush.color, false);
    }
    stroke || fill
}

fn end_shape(p: &mut PdfPage<'_, '_>, closed: bool) {
    let fill = closed && !p.state.brush.none;
    let stroke = p.state.pen.style != 5;
    if closed {
        p.stream.bytes(b"h ");
    }
    p.stream.bytes(if !fill {
        b"S"
    } else if stroke {
        b"B"
    } else {
        b"f"
    });
    if fill && p.state.fill != 2 {
        p.stream.bytes(b"*");
    }
    p.stream.bytes(b"\n");
}

fn line_to(p: &mut PdfPage<'_, '_>, x: i32, y: i32) {
    let end = point_pdf(&p.state, x as f64, y as f64);
    if p.state.pen.style != 5 && clipping(p) {
        if p.strokes == 0 {
            pen_style(p);
        }
        let start = p.state.pos;
        p.stream.print(format_args!(
            "{:.0} {:.0} m {:.0} {:.0} l\n",
            start.x, start.y, end.x, end.y
        ));
        p.strokes += 1;
        if p.strokes >= 512 {
            flush_lines(p);
        }
    }
    p.state.pos = end;
}

fn rectangle_pdf(p: &mut PdfPage<'_, '_>, r: _RECTL, ellipse: bool) {
    if !begin_shape(p, true) {
        return;
    }
    let a = point_pdf(&p.state, r.left as f64, r.top as f64);
    let b = point_pdf(&p.state, r.right as f64, r.bottom as f64);
    if !ellipse {
        p.stream.print(format_args!(
            "{:.0} {:.0} {:.0} {:.0} re ",
            a.x,
            a.y,
            b.x - a.x,
            b.y - a.y
        ));
    } else {
        let c = mul(add(a, b), 0.5);
        let radius = mul(sub(b, a), 0.5);
        let mut axis = v(radius.x, 0.);
        let mut tangent = v(0., radius.y);
        p.stream.print(format_args!("{:.3} {:.3} m\n", b.x, c.y));
        for _ in 0..4 {
            let p1 = add(c, add(axis, mul(tangent, 0.55228475)));
            let p2 = add(c, add(tangent, mul(axis, 0.55228475)));
            let end = add(c, tangent);
            p.stream.print(format_args!(
                "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c\n",
                p1.x, p1.y, p2.x, p2.y, end.x, end.y
            ));
            (axis, tangent) = (tangent, mul(axis, -1.));
        }
    }
    end_shape(p, true);
}

// EMF declares a single trailing item even for a record containing many
// points. Decode the actual record length, including the 16-bit point form.
fn poly_points(words: &[u32], compact: bool) -> Option<impl Iterator<Item = (f64, f64)> + '_> {
    let first = offset_of!(tagEMRPOLYLINE, aptl) / 4;
    let count = *words.get(first - 1)? as usize;
    let stride = if compact { 1 } else { 2 };
    let data = words.get(first..)?.get(..count.checked_mul(stride)?)?;
    Some(data.chunks_exact(stride).map(move |xy| {
        if compact {
            (f64::from(xy[0] as i16), f64::from((xy[0] >> 16) as i16))
        } else {
            (f64::from(xy[0] as i32), f64::from(xy[1] as i32))
        }
    }))
}

fn poly_pdf(p: &mut PdfPage<'_, '_>, words: &[u32]) -> bool {
    let Some(&kind) = words.first() else {
        return false;
    };
    let compact = kind >= 85;
    let kind = if compact { kind - 85 + 2 } else { kind };
    let closed = kind == 3;
    let curve = matches!(kind, 2 | 5);
    let to = matches!(kind, 6 | 5);
    let Some(points) = poly_points(words, compact) else {
        return false;
    };
    if !begin_shape(p, closed) {
        return true;
    }
    if to {
        p.stream
            .print(format_args!("{:.0} {:.0} m ", p.state.pos.x, p.state.pos.y));
    }
    for (i, (x, y)) in points.enumerate() {
        let pt = point_pdf(&p.state, x, y);
        p.stream.print(format_args!("{:.0} {:.0} ", pt.x, pt.y));
        if i == 0 && !to {
            p.stream.bytes(b"m ");
        } else if !curve {
            p.stream.bytes(b"l ");
        } else if (i + usize::from(to)) % 3 == 0 {
            p.stream.bytes(b"c ");
        }
        if to {
            p.state.pos = pt;
        }
    }
    end_shape(p, closed);
    true
}

static WIDTHS: [[i32; 95]; 2] = [
    [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ],
    [
        278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722,
        722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611,
        611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556,
        500, 389, 280, 389, 584,
    ],
];
fn advance(c: u8, bold: bool) -> i32 {
    if (32..=126).contains(&c) {
        return WIDTHS[usize::from(bold)][usize::from(c - 32)];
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

fn win_char(mut c: u16, unicode: &mut bool) -> u8 {
    match c {
        8242 => return b'\'',
        8243 => return b'"',
        8722 | 8208 | 8209 => return b'-',
        9 | 8201 | 8239 => return b' ',
        0..=127 => return c as u8,
        _ => {}
    }
    let mut fallback = 0;
    let mut byte = b'?' as i8;
    // SAFETY: the input and output are one unit each. Windows writes the
    // fallback flag and never modifies the replacement string.
    let ok = unsafe {
        WideCharToMultiByte(
            1252,
            1024,
            &mut c,
            1,
            &mut byte,
            1,
            c"?".as_ptr().cast_mut(),
            &mut fallback,
        )
    };
    *unicode |= ok == 0 || fallback != 0;
    byte as u8
}

// Reserve a full em for characters drawn by the Unicode outline path.
#[no_mangle]
pub extern "C" fn paper_advance(c: u16, bold: bool) -> i32 {
    let mut unicode = false;
    let code = win_char(c, &mut unicode);
    if unicode {
        1000
    } else {
        advance(code, bold)
    }
}

fn label_width(units: &mut [u16], bold: bool, upper: bool) -> f64 {
    if upper && !units.is_empty() {
        // SAFETY: Windows changes case in place, without expanding the text.
        unsafe { CharUpperBuffW(units.as_mut_ptr(), units.len() as u32) };
    }
    let mut chars = units.iter().copied().peekable();
    let mut width = 0;
    while let Some(c) = chars.next() {
        width += paper_advance(c, bold);
        if (0xd800..=0xdbff).contains(&c) {
            chars.next_if(|n| (0xdc00..=0xdfff).contains(n));
        }
    }
    f64::from(width) / 1000.0
}

pub(crate) fn paper_width(text: &CStr, bold: bool, upper: bool) -> f64 {
    let mut local = [0u16; 256];
    let mut units = windows_units(text);
    let mut count = 0;
    for unit in units.by_ref().take(local.len()) {
        local[count] = unit;
        count += 1;
    }
    if count < local.len() {
        return label_width(&mut local[..count], bold, upper);
    }
    let mut all = Vec::from(local);
    all.extend(units.take(65537 - count));
    if all.len() > 65536 {
        return 360.0;
    }
    label_width(&mut all, bold, upper)
}

/// # Safety
/// The argument must be null or a valid terminated string.
#[no_mangle]
pub unsafe extern "C" fn paper_text_width(s: *mut i8, bold: bool, upper: bool) -> f64 {
    if s.is_null() {
        return 0.;
    }
    // SAFETY: the source is borrowed for measurement only.
    paper_width(unsafe { CStr::from_ptr(s) }, bold, upper)
}

/// A selected font and the corresponding GDI outline path on a private DC.
struct GlyphTrace<'a> {
    dc: &'a mut MemoryDc,
    font: std::ptr::NonNull<c_void>,
    previous: std::ptr::NonNull<c_void>,
}

impl<'a> GlyphTrace<'a> {
    fn select(dc: &'a mut MemoryDc, style: PdfFont) -> Option<Self> {
        // SAFETY: all options are fixed and the face name is a static
        // terminated string. The memory DC remains borrowed until Drop.
        let font = std::ptr::NonNull::new(unsafe {
            CreateFontW(
                -256,
                0,
                0,
                0,
                if style.bold { 700 } else { 400 },
                style.italic as u32,
                0,
                0,
                1,
                4,
                0,
                4,
                0,
                wide_ptr!("Segoe UI"),
            )
        })?;
        // SAFETY: the font and memory DC belong to this thread.
        let old = unsafe { SelectObject(dc.raw(), font.as_ptr()) };
        let Some(previous) = std::ptr::NonNull::new(old).filter(|p| p.as_ptr() as isize != -1)
        else {
            // SAFETY: selection failed, so the font is not in use.
            unsafe {
                DeleteObject(font.as_ptr());
            }
            return None;
        };
        Some(Self { dc, font, previous })
    }

    fn path(&mut self, text: &[u16], glyphs: bool) -> Option<(i32, Vec<tagPOINT>, Vec<u8>)> {
        let dc = self.dc.raw();
        let input = text.as_ptr().cast_mut();
        let n = i32::try_from(text.len()).ok()?;
        let mut ext = tagSIZE::default();
        // SAFETY: both measurement APIs read the same n code units, as
        // glyph indices or UTF-16. GDI does not retain the input or output.
        let count = unsafe {
            SetTextAlign(dc, 24);
            SetBkMode(dc, 1);
            let measured = if glyphs {
                GetTextExtentPointI(dc, input, n, &mut ext)
            } else {
                GetTextExtentPoint32W(dc, input, n, &mut ext)
            };
            if measured == 0
                || ext.cx <= 0
                || BeginPath(dc) == 0
                || ExtTextOutW(
                    dc,
                    0,
                    0,
                    if glyphs { 16 } else { 0 },
                    null_mut(),
                    input,
                    n as u32,
                    null_mut(),
                ) == 0
                || EndPath(dc) == 0
            {
                return None;
            }
            GetPath(dc, null_mut(), null_mut(), 0)
        };
        if !(1..1_000_000).contains(&count) {
            return None;
        }
        let mut points = vec![tagPOINT::default(); count as usize];
        let mut kinds = vec![0; count as usize];
        // SAFETY: the two owned output slices both hold count entries.
        if unsafe { GetPath(dc, points.as_mut_ptr(), kinds.as_mut_ptr(), count) } != count {
            return None;
        }
        Some((ext.cx, points, kinds))
    }
}

impl Drop for GlyphTrace<'_> {
    fn drop(&mut self) {
        // SAFETY: discard any partial path and deselect the owned font
        // before deletion. The DC still belongs to this guard's caller.
        unsafe {
            AbortPath(self.dc.raw());
            SelectObject(self.dc.raw(), self.previous.as_ptr());
            DeleteObject(self.font.as_ptr());
        }
    }
}

fn outline_label(
    dc: &mut MemoryDc,
    style: PdfFont,
    f: &mut PdfStream<'_>,
    text: &[u16],
    width: f64,
    size: f64,
    glyphs: bool,
) -> bool {
    let Some((cx, points, kinds)) =
        GlyphTrace::select(dc, style).and_then(|mut trace| trace.path(text, glyphs))
    else {
        return false;
    };
    f.print(format_args!(
        "q {:.8} 0 0 {:.8} 0 0 cm\n",
        width / f64::from(cx),
        size / 256.0
    ));
    let mut i = 0;
    while i < points.len() {
        let kind = kinds[i] & !1;
        if kind == 4 && i + 2 < points.len() {
            for pt in &points[i..i + 3] {
                f.print(format_args!("{} {} ", pt.x, pt.y));
            }
            f.bytes(b"c\n");
            i += 2;
        } else {
            let op = if kind == 6 { 'm' } else { 'l' };
            f.print(format_args!("{} {} {op}\n", points[i].x, points[i].y));
        }
        if kinds[i] & 1 != 0 {
            f.bytes(b"h\n");
        }
        i += 1;
    }
    f.bytes(b"f Q\n");
    true
}

fn record_text(words: &[u32], offset: u32, count: usize) -> Option<&[u16]> {
    if offset % 2 != 0 {
        return None;
    }
    let start = offset as usize / 2;
    // SAFETY: each initialized DWORD contains two aligned, valid u16 values.
    let units = unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 2) };
    units.get(start..start.checked_add(count)?)
}

// Negate in the integer domain to keep a zero rotation positive in PDF
// matrices. Widen first so even a malformed minimum LONG is representable.
fn font_angle(angle: i32) -> f64 {
    (-i64::from(angle)) as f64 * (std::f64::consts::PI / 1800.)
}

fn text_pdf(p: &mut PdfPage<'_, '_>, words: &[u32]) -> bool {
    let first = offset_of!(tagEMREXTTEXTOUTA, emrtext) / 4;
    let Some(&[x, y, count, offset, options, l, t, r, b, dx, ..]) = words.get(first..) else {
        return false;
    };
    if count == 0 || !clipping(p) {
        return true;
    }
    if count > 65535 {
        return false;
    }
    let n = count as usize;
    let Some(text) = record_text(words, offset, n) else {
        return false;
    };
    let mut width: f64 = 0.;
    if dx != 0 && dx % 4 == 0 {
        let start = dx as usize / 4;
        if let Some(distances) = words.get(start..start + n) {
            width = distances.iter().map(|&v| f64::from(v as i32)).sum();
        }
    }
    let s = &p.state;
    let glyphs = options & 16 != 0;
    let mut unicode = glyphs;
    let mut advance0 = 0.0;
    let mut buf = Vec::with_capacity(n);
    for &ch in text {
        let byte = if glyphs {
            b'?'
        } else {
            win_char(ch, &mut unicode)
        };
        advance0 += f64::from(advance(byte, s.font.bold));
        buf.push(byte);
    }
    let size = clamp(s.font.size as f64, 1., 10000.) * (s.viewport.y / s.extent.y).abs();
    let normal = size * advance0 / 1000.;
    width = if width > 0. {
        width * (s.viewport.x / s.extent.x).abs()
    } else {
        normal
    };
    let angle = font_angle(s.font.angle);
    let c = cos(angle);
    let sn = sin(angle);
    let origin = point_pdf(s, f64::from(x as i32), f64::from(y as i32));
    let x = match s.align & 6 {
        6 => -width * 0.5,
        2 => -width,
        _ => 0.,
    };
    let y = match s.align & 24 {
        24 => 0.,
        8 => -0.24 * size,
        _ => 1.04 * size,
    };
    let pos = add(origin, v(x * c - y * sn, x * sn + y * c));
    let f = &mut p.stream;
    f.bytes(b"q\n");
    if options & 4 != 0 {
        let clip = clip_rect(s, rect(l, t, r, b));
        let (w, h) = rect_size(clip);
        f.print(format_args!("{} {} {w} {h} re W n\n", clip.left, clip.top));
    }
    f.print(format_args!(
        "{c:.7} {sn:.7} {:.7} {c:.7} {:.3} {:.3} cm\n",
        -sn, pos.x, pos.y
    ));
    if s.mode == 2 {
        rgb(f, s.bg, false);
        f.print(format_args!(
            "0 {:.3} {width:.3} {:.3} re f\n",
            -size * 1.04,
            size * 1.31
        ));
    }
    rgb(f, s.text, false);
    if unicode && !glyphs {
        f.bytes(b"/Span << /ActualText <FEFF");
        for &ch in text {
            f.print(format_args!("{ch:04X}"));
        }
        f.bytes(b"> >> BDC\n");
    }
    let outlined = unicode && outline_label(&mut p.measure, s.font, f, text, width, size, glyphs);
    if !glyphs || !outlined {
        let font = 1 + s.font.bold as i32 + 2 * s.font.italic as i32;
        let mode = if outlined { 3 } else { 0 };
        f.print(format_args!(
            "BT /F{font} {size:.3} Tf {:.6} 0 0 -1 0 0 Tm {mode} Tr ",
            width / normal.max(0.01)
        ));
        encode_pdf_string(&buf, |bytes| f.bytes(bytes));
        f.bytes(b" Tj ET\n");
    }
    if unicode && !glyphs {
        f.bytes(b"EMC\n");
    }
    if s.font.underline {
        f.print(format_args!(
            "0 {:.3} {width:.3} {:.3} re f\n",
            size * 0.12,
            size * 0.055
        ));
    }
    f.bytes(b"Q\n");
    true
}

/// Walk a WIC PNG twice, once for the PDF byte count and once for output.
/// The IDAT payload is already compressed with the required predictor.
fn png_data(png: &[u8], width: i32, height: i32, mut write: impl FnMut(&[u8])) -> Option<usize> {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut first = true;
    let mut total = 0usize;
    loop {
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let kind = rest.get(4..8)?;
        let body = rest.get(8..)?.get(..size)?;
        // Skip the four-byte CRC only after verifying its storage.
        rest = rest.get(8..)?.get(size..)?.get(4..)?;
        if first {
            if kind != b"IHDR"
                || body.len() != 13
                || body[..4] != width.to_be_bytes()
                || body[4..8] != height.to_be_bytes()
                || body[8..] != [8, 2, 0, 0, 0]
            {
                return None;
            }
            first = false;
        } else if kind == b"IDAT" {
            total = total.checked_add(size)?;
            write(body);
        } else if kind == b"IEND" {
            return (size == 0 && total > 0).then_some(total);
        }
    }
}

fn image_stream(f: &NativeOutput, png: &[u8], w: i32, h: i32, mask: i32) -> bool {
    let Some(payload) = png_data(png, w, h, |_| {}) else {
        return false;
    };
    f.print(format_args!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 "));
    if mask != 0 {
        f.print(format_args!("/SMask {mask} 0 R "));
    }
    f.print(format_args!("/Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns {w} /Colors 3 /BitsPerComponent 8 >> /Length {payload} >>\nstream\n"));
    if png_data(png, w, h, |bytes| f.bytes(bytes)) != Some(payload) {
        return false;
    }
    f.bytes(b"\nendstream\nendobj\n");
    f.position().is_some_and(|end| end < MAX_FILE)
}

struct Raster {
    w: i32,
    h: i32,
    pixels: Vec<u8>,
    transparent: bool,
}

impl Raster {
    /// Decode 24- or 32-bit DIB rows, respecting DWORD stride, orientation
    /// and the premultiplied channels on EMR_ALPHABLEND records.
    fn decode(info: &[u8], bits: &[u8], alpha: bool) -> Option<Self> {
        let header = info.get(..size_of::<tagBITMAPINFOHEADER>())?;
        let w = i32::from_le_bytes(header[4..8].try_into().ok()?);
        let signed_height = i32::from_le_bytes(header[8..12].try_into().ok()?);
        let h = signed_height.checked_abs()?;
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return None;
        }
        let bpp = match u16::from_le_bytes(header[14..16].try_into().ok()?) {
            24 => 3,
            32 => 4,
            _ => return None,
        };
        let row_bytes = w as usize * bpp;
        let stride = (row_bytes + 3) & !3;
        let source = bits.get(..stride * h as usize)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(w as usize * h as usize * 4).ok()?;
        let mut transparent = false;
        for y in 0..h as usize {
            let row = if signed_height < 0 {
                y
            } else {
                h as usize - 1 - y
            };
            let start = stride * row;
            for pixel in source[start..start + row_bytes].chunks_exact(bpp) {
                let opacity = if alpha && bpp == 4 { pixel[3] } else { 255 };
                if opacity == 255 {
                    pixels.extend_from_slice(&pixel[..3]);
                } else {
                    transparent = true;
                    let a = u32::from(opacity);
                    for &ch in &pixel[..3] {
                        let value = (u32::from(ch) * 255 + a / 2).checked_div(a).unwrap_or(0);
                        pixels.push(value.min(255) as u8);
                    }
                }
                pixels.push(opacity);
            }
        }
        Some(Self {
            w,
            h,
            pixels,
            transparent,
        })
    }

    fn record(words: &[u32]) -> Option<Self> {
        let (start, alpha) = match words.first()? {
            81 => (offset_of!(tagEMRSTRETCHDIBITS, offBmiSrc), false),
            114 => (offset_of!(tagEMRALPHABLEND, offBmiSrc), true),
            _ => return None,
        };
        let min = if alpha {
            size_of::<tagEMRALPHABLEND>()
        } else {
            size_of::<tagEMRSTRETCHDIBITS>()
        };
        let bytes = bgra_bytes(words);
        if bytes.len() < min {
            return None;
        }
        let &[info, info_size, bits, bits_size, ..] = words.get(start / 4..)? else {
            return None;
        };
        let section = |offset: u32, len: u32| {
            if (offset as usize) < min {
                return None;
            }
            bytes.get(offset as usize..)?.get(..len as usize)
        };
        Self::decode(section(info, info_size)?, section(bits, bits_size)?, alpha)
    }
}

impl Pdf<'_> {
    fn embed(&mut self, image: Raster) -> Option<usize> {
        let Raster {
            w,
            h,
            pixels,
            transparent,
        } = image;
        let hash = crate::fnv64(14695981039346656037, pixels.iter().copied());
        if let Some(i) = self
            .images
            .iter()
            .position(|im| (im.hash, im.w, im.h) == (hash, w, h))
        {
            return Some(i);
        }
        if self.images.len() >= IMAGE_LIMIT {
            return None;
        }
        let mut mask = 0;
        if transparent {
            mask = self.next_object()?;
            if mask >= OBJECT_LIMIT {
                return None;
            }
            self.file.print(format_args!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8 "));
            let mut stream = PdfStream::new(self.file, mask + 1);
            let mut part = [0; 4096];
            for chunk in pixels.chunks(4 * part.len()) {
                for (dst, pixel) in part.iter_mut().zip(chunk.chunks_exact(4)) {
                    *dst = pixel[3];
                }
                stream.bytes(&part[..chunk.len() / 4]);
                if stream.failed {
                    return None;
                }
            }
            if !stream.finish(self) {
                return None;
            }
        }
        let obj = self.next_object()?;
        if !with_rgb_png(self.factory, w, h, &pixels, |png| {
            image_stream(self.file, png, w, h, mask)
        })? {
            return None;
        }
        let index = self.images.len();
        self.images.push(PdfImage { hash, obj, w, h });
        Some(index)
    }
}

fn bitmap_bounds(state: &PdfState, words: &[u32]) -> Option<(V, V)> {
    let kind = *words.first()?;
    let (min, extent) = match kind {
        81 => (
            size_of::<tagEMRSTRETCHDIBITS>(),
            offset_of!(tagEMRSTRETCHDIBITS, cxDest),
        ),
        114 => (
            size_of::<tagEMRALPHABLEND>(),
            offset_of!(tagEMRALPHABLEND, cxDest),
        ),
        76 => (size_of::<tagEMRBITBLT>(), offset_of!(tagEMRBITBLT, cxDest)),
        _ => return None,
    };
    if std::mem::size_of_val(words) < min {
        return None;
    }
    let &[x, y, ..] = words.get(offset_of!(tagEMRBITBLT, xDest) / 4..)? else {
        return None;
    };
    let &[w, h, ..] = words.get(extent / 4..)? else {
        return None;
    };
    let (x, y) = (x as i32 as f64, y as i32 as f64);
    Some((
        point_pdf(state, x, y),
        point_pdf(state, x + w as i32 as f64, y + h as i32 as f64),
    ))
}

impl PdfPage<'_, '_> {
    fn scan(&mut self, words: &[u32]) -> bool {
        if !matches!(words.first(), Some(81 | 114)) {
            return true;
        }
        if self.raster.len() >= 2 * IMAGE_LIMIT {
            return false;
        }
        let Some(index) = Raster::record(words).and_then(|r| self.doc.embed(r)) else {
            return false;
        };
        self.raster.push(index);
        self.referenced[index] = true;
        true
    }

    fn bitmap(&mut self, words: &[u32]) -> bool {
        let Some(&index) = self.raster.get(self.next) else {
            return false;
        };
        self.next += 1;
        let Some((from, to)) = bitmap_bounds(&self.state, words) else {
            return false;
        };
        if clipping(self) {
            self.stream.print(format_args!(
                "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{} Do Q\n",
                to.x - from.x,
                from.y - to.y,
                from.x,
                to.y,
                index + 1
            ));
        }
        true
    }
}

fn stock_object(state: &mut PdfState, stock: u32) {
    match stock {
        0..=5 | 18 => {
            let shade: u32 = match stock {
                4 => 0,
                3 => 64,
                2 => 128,
                1 => 192,
                _ => 255,
            };
            state.brush = PdfBrush {
                color: shade * 0x010101,
                none: stock == 5,
            };
        }
        6..=8 | 19 => {
            state.pen = PdfPen {
                color: if stock == 6 { 0xffffff } else { 0 },
                width: 1.,
                style: if stock == 8 { 5 } else { 0 },
                ..Default::default()
            }
        }
        _ => {
            state.font = PdfFont {
                size: 12,
                ..Default::default()
            }
        }
    }
}

fn object_record(state: &mut PdfState, objects: &mut [PdfObject], words: &[u32]) -> Option<()> {
    let &[kind, _, key, ref data @ ..] = words else {
        return None;
    };
    if kind == 37 && key & 0x80000000 != 0 {
        stock_object(state, key & 0x7fffffff);
        return Some(());
    }
    let object = objects.get_mut(key as usize)?;
    match kind {
        38 => {
            let &[style, width, _, color, ..] = data else {
                return None;
            };
            *object = PdfObject::Pen(PdfPen {
                color,
                width: f64::from(width as i32).max(0.4),
                style: (style & 15) as i32,
                ..Default::default()
            });
        }
        95 => {
            let start = offset_of!(tagEMREXTCREATEPEN, elp) / 4;
            let &[style, width, _, color, _, count, ref remaining @ ..] = words.get(start..)?
            else {
                return None;
            };
            let mut pen = PdfPen {
                color,
                width: f64::from(width),
                style: (style & 15) as i32,
                n: count as usize,
                ..Default::default()
            };
            pen.dash
                .get_mut(..pen.n)?
                .copy_from_slice(remaining.get(..pen.n)?);
            *object = PdfObject::Pen(pen);
        }
        39 => {
            let &[style, color, _, ..] = data else {
                return None;
            };
            *object = PdfObject::Brush(PdfBrush {
                color,
                none: style == 1,
            });
        }
        82 => {
            // LOGFONTW is the first part of EXTLOGFONTW. Its flags share
            // one little-endian DWORD, immediately after the font weight.
            let &[height, _, escapement, _, weight, flags, ..] = data else {
                return None;
            };
            *object = PdfObject::Font(PdfFont {
                size: (height as i32).checked_abs()?,
                angle: escapement as i32,
                bold: weight as i32 >= 600,
                italic: flags & 0xff != 0,
                underline: flags & 0xff00 != 0,
            });
        }
        37 => match *object {
            PdfObject::Pen(pen) => state.pen = pen,
            PdfObject::Brush(brush) => state.brush = brush,
            PdfObject::Font(font) => state.font = font,
            PdfObject::Empty => return None,
        },
        40 => *object = PdfObject::Empty,
        _ => return None,
    }
    Some(())
}

fn rect(l: u32, t: u32, r: u32, b: u32) -> _RECTL {
    _RECTL {
        left: l as i32,
        top: t as i32,
        right: r as i32,
        bottom: b as i32,
    }
}

fn intersect(a: tagRECT, b: tagRECT) -> tagRECT {
    let area = tagRECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    if area.right <= area.left || area.bottom <= area.top {
        tagRECT::default()
    } else {
        area
    }
}

fn clip_region(params: &[u32], current: tagRECT, w: i32, h: i32) -> Option<tagRECT> {
    let &[size, mode, ref region @ ..] = params else {
        return None;
    };
    let clip = if size == 0 {
        tagRECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        }
    } else {
        if size < size_of::<_RGNDATAHEADER>() as u32
            || size as usize > std::mem::size_of_val(region)
        {
            return None;
        }
        let &[_, _, count, _, l, t, r, b, ..] = region else {
            return None;
        };
        if count > 1 {
            return None;
        }
        tagRECT {
            left: l as i32,
            top: t as i32,
            right: r as i32,
            bottom: b as i32,
        }
    };
    match mode {
        5 => Some(clip),
        1 => Some(intersect(current, clip)),
        _ => None,
    }
}

impl PdfPage<'_, '_> {
    fn translate(&mut self, words: &[u32]) -> Option<()> {
        let &[kind, bytes, ref params @ ..] = words else {
            return None;
        };
        if bytes as usize != std::mem::size_of_val(words) {
            return None;
        }
        if !matches!(kind, 54 | 27) {
            flush_lines(self);
        }
        let s = &mut self.state;
        match kind {
            1 | 14 | 21 | 13 | 70 | 20 | 58 | 16 => {}
            33 => {
                if self.stack.len() >= MAX_CLIP_DEPTH {
                    return None;
                }
                self.stack.push(*s);
            }
            34 => {
                let delta = *params.first()? as i32;
                if delta >= 0 {
                    return None;
                }
                let depth = self
                    .stack
                    .len()
                    .checked_sub(delta.unsigned_abs() as usize)?;
                *s = *self.stack.get(depth)?;
                self.stack.truncate(depth);
            }
            38 | 95 | 39 | 82 | 37 | 40 => object_record(s, &mut self.objects, words)?,
            17 => {
                if !matches!(params.first(), Some(1 | 8)) {
                    return None;
                }
            }
            10 | 12 | 9 | 11 | 27 | 54 => {
                let &[x, y, ..] = params else {
                    return None;
                };
                let value = v(x as i32 as f64, y as i32 as f64);
                match kind {
                    10 => s.window = value,
                    12 => s.origin = value,
                    27 => s.pos = point_pdf(s, value.x, value.y),
                    54 => line_to(self, x as i32, y as i32),
                    _ if value.x == 0. || value.y == 0. => return None,
                    9 => s.extent = value,
                    _ => s.viewport = value,
                }
            }
            30 | 42 | 43 => {
                let &[l, t, r, b, ..] = params else {
                    return None;
                };
                let bounds = rect(l, t, r, b);
                if kind == 30 {
                    s.clip = intersect(s.clip, clip_rect(s, bounds));
                } else {
                    rectangle_pdf(self, bounds, kind == 42);
                }
            }
            75 => s.clip = clip_region(params, s.clip, self.w, self.h)?,
            19 => s.fill = *params.first()? as i32,
            18 => s.mode = *params.first()? as i32,
            22 => s.align = *params.first()?,
            24 => s.text = *params.first()?,
            25 => s.bg = *params.first()?,
            84 => text_pdf(self, words).then_some(())?,
            2..=6 | 85..=89 => poly_pdf(self, words).then_some(())?,
            76 => {
                let color = match *words.get(offset_of!(tagEMRBITBLT, dwRop) / 4)? {
                    16711778 => 0xffffff,
                    66 => 0,
                    15728673 => s.brush.color,
                    _ => return None,
                };
                let (a, b) = bitmap_bounds(s, words)?;
                if clipping(self) {
                    rgb(&mut self.stream, color, false);
                    self.stream.print(format_args!(
                        "{:.0} {:.0} {:.0} {:.0} re f\n",
                        a.x,
                        a.y,
                        b.x - a.x,
                        b.y - a.y
                    ));
                }
            }
            81 | 114 => self.bitmap(words).then_some(())?,
            _ => return None,
        }
        (!self.stream.failed && self.doc.file.ok()).then_some(())
    }
}

impl<'p, 'a> PdfPage<'p, 'a> {
    fn new(doc: &'p mut Pdf<'a>, emf: &SheetMetafile, w: i32, h: i32) -> Option<Self> {
        let header = emf.header()?;
        if header.nBytes as usize >= MAX_STREAM {
            return None;
        }
        let stream = PdfStream::new(doc.file, doc.n + 3);
        Some(Self {
            doc,
            stream,
            w,
            h,
            objects: vec![PdfObject::Empty; header.nHandles as usize],
            state: PdfState {
                extent: v(1., 1.),
                viewport: v(1., 1.),
                pen: PdfPen {
                    width: 1.,
                    ..Default::default()
                },
                brush: PdfBrush {
                    color: 0xffffff,
                    none: false,
                },
                font: PdfFont {
                    size: 12,
                    ..Default::default()
                },
                bg: 0xffffff,
                mode: 2,
                fill: 1,
                clip: tagRECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
                ..Default::default()
            },
            stack: Vec::new(),
            last_clip: tagRECT::default(),
            strokes: 0,
            clipped: false,
            referenced: vec![false; IMAGE_LIMIT],
            raster: Vec::new(),
            next: 0,
            measure: MemoryDc::screen()?,
        })
    }

    fn write(&mut self, emf: &SheetMetafile, index: i32, frame: PaperFrame) -> bool {
        let f = self.doc.file;
        let resources = self.doc.n + 1;
        let contents = resources + 1;
        let width = frame.w * 72.;
        let height = frame.h * 72.;
        if self.stream.length_id > OBJECT_LIMIT || !self.doc.object(index + 3) {
            return false;
        }
        f.print(format_args!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width:.5} {height:.5}] /Resources {resources} 0 R /Contents {contents} 0 R >>\nendobj\n"));
        self.doc.n = self.stream.length_id;
        if !emf.visit(SheetStyle::default(), |words| self.scan(words))
            || !self.doc.object(resources)
        {
            return false;
        }
        f.bytes(b"<< /Font << ");
        for i in 0..4 {
            f.print(format_args!("/F{} {} 0 R ", i + 1, self.doc.font + i));
        }
        f.bytes(b">> ");
        if !self.raster.is_empty() {
            f.bytes(b"/XObject << ");
            for (i, image) in self.doc.images.iter().enumerate() {
                if self.referenced[i] {
                    f.print(format_args!("/Im{} {} 0 R ", i + 1, image.obj));
                }
            }
            f.bytes(b">> ");
        }
        f.bytes(b">>\nendobj\n");
        if !self.doc.object(contents) {
            return false;
        }
        f.bytes(b"<< ");
        self.stream.print(format_args!(
            "q {:.9} 0 0 {:.9} 0 {height:.5} cm 1 j 1 J\n",
            width / self.w as f64,
            -height / self.h as f64
        ));
        if !emf.visit(self.doc.style, |words| self.translate(words).is_some())
            || self.next != self.raster.len()
        {
            return false;
        }
        flush_lines(self);
        if self.clipped {
            self.stream.bytes(b"Q\n");
        }
        self.stream.bytes(b"Q");
        self.stream.finish(self.doc)
    }
}

fn valid_order(layout: PlanRef<'_>, order: &[i32]) -> bool {
    let sheets = layout.field(c"sheets");
    sheets.kind() == ARRAY
        && (1..=128).contains(&order.len())
        && layout.field(c"master").count() <= 2048
        && order.iter().all(|&i| {
            let items = sheets.at(i).field(c"items");
            items.kind() == ARRAY && items.count() <= 2048
        })
}

/// # Safety
/// The editor thread keeps the layout and project live for the recording.
/// The binary CRT stream is borrowed for this export and stays open.
pub(crate) unsafe fn pdf_pages(
    file: *mut c_void,
    layout: *mut Json,
    order: &[i32],
    style: SheetStyle,
) -> bool {
    // SAFETY: the validation borrow ends before any drawing callback.
    if file.is_null() || !valid_order(unsafe { PlanRef::from_raw(layout) }, order) {
        return false;
    }
    let _busy = EditorGuard::enter();
    let _apartment = ComApartment::single_threaded();
    // SAFETY: factory and all encoded streams drop before this apartment.
    let Some(factory) = (unsafe { imaging_factory() }) else {
        return false;
    };
    let write = |out: &NativeOutput| {
        let n = order.len() as i32;
        let mut doc = Pdf {
            file: out,
            offsets: vec![0; OBJECT_LIMIT as usize + 1],
            n: 0,
            font: 3 + n,
            info: 7 + n,
            factory: &factory,
            images: Vec::new(),
            style,
        };
        out.bytes(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
        if !doc.object(1) {
            return false;
        }
        out.bytes(b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        if !doc.object(2) {
            return false;
        }
        out.print(format_args!("<< /Type /Pages /Count {n} /Kids ["));
        for i in 0..n {
            out.print(format_args!("{} 0 R ", i + 3));
        }
        out.bytes(b"] >>\nendobj\n");
        doc.n = doc.info;
        for (index, &page) in order.iter().enumerate() {
            // SAFETY: resolve the page afresh after any earlier callbacks.
            // Keep plan borrows out of composition, which may render previews.
            let sheet = unsafe { at(get(layout, c"sheets".as_ptr().cast_mut()), page) };
            if sheet.is_null() {
                return false;
            }
            let frame = unsafe { sheet_frame(layout, sheet) };
            let (w, h) = (round(frame.w * 102.) as i32, round(frame.h * 102.) as i32);
            if w <= 0 || h <= 0 {
                return false;
            }
            let area = tagRECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            // SAFETY: the drawing remains live under the editor guard.
            let Some(emf) = (unsafe { SheetMetafile::record(layout, sheet, area) }) else {
                return false;
            };
            let Some(mut out_page) = PdfPage::new(&mut doc, &emf, w, h) else {
                return false;
            };
            if !out_page.write(&emf, index as i32, frame) {
                return false;
            }
        }
        // SAFETY: no page recording is active while reading the title.
        doc.finish(unsafe { PlanRef::from_raw(layout) }.field(c"titleBlock"))
    };
    // SAFETY: the caller supplies an exclusively borrowed binary stream.
    unsafe { NativeOutput::with(file, write) }.unwrap_or(false)
}

/// # Safety
/// The host lends a live layout, writable stream and either a null order
/// or an initialized array of n sheet indices on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn write_layout_pdf(
    f: *mut c_void,
    layout: *mut Json,
    order: *mut i32,
    n: i32,
) -> bool {
    // SAFETY: the styled writer has the identical native input contract.
    unsafe { write_styled_pdf(f, layout, order, n, SheetStyle::default()) }
}

/// # Safety
/// The same native preconditions as write_layout_pdf apply.
#[no_mangle]
pub unsafe extern "C" fn write_styled_pdf(
    f: *mut c_void,
    layout: *mut Json,
    order: *mut i32,
    n: i32,
    style: SheetStyle,
) -> bool {
    if !(1..=128).contains(&n) {
        return false;
    }
    let indices: Vec<i32> = if order.is_null() {
        (0..n).collect()
    } else {
        // SAFETY: at most 128 initialized indices. Copy before callbacks.
        unsafe { std::slice::from_raw_parts(order, n as usize) }.to_vec()
    };
    // SAFETY: the stream and drawing remain borrowed for this export.
    unsafe { pdf_pages(f, layout, &indices, style) }
}

#[cfg(test)]
mod emf_tests {
    #[test]
    fn short_records_cannot_reach_object_or_bitmap_storage() {
        let mut state = PdfState::default();
        let mut objects = [PdfObject::Empty; 2];
        for kind in [38, 39, 82, 95] {
            assert!(object_record(&mut state, &mut objects, &[kind, 12, 1]).is_none());
        }
        assert!(object_record(&mut state, &mut objects, &[37, 12, 2]).is_none());
        assert!(object_record(&mut state, &mut objects, &[37, 12, 1]).is_none());
        let pen = [38, 28, 1, 1, 3, 0, 0xff];
        assert!(object_record(&mut state, &mut objects, &pen).is_some());
        assert!(object_record(&mut state, &mut objects, &[37, 12, 1]).is_some());
        assert_eq!((state.pen.width, state.pen.color), (3., 0xff));
        assert!(object_record(&mut state, &mut objects, &[40, 12, 1]).is_some());
        assert!(object_record(&mut state, &mut objects, &[37, 12, 1]).is_none());
        for kind in [76, 81, 114] {
            let record = [kind, 8];
            assert!(bitmap_bounds(&state, &record).is_none());
            assert!(Raster::record(&record).is_none());
        }
        assert!(clip_region(&[32, 5, 0], tagRECT::default(), 1, 1).is_none());
    }

    #[test]
    fn bitmap_rows_check_padding_orientation_and_alpha() {
        let mut info = [0; 40];
        info[4] = 1;
        info[8] = 2;
        info[14] = 24;
        let bytes = [1, 2, 3, 0, 4, 5, 6, 0];
        let r = Raster::decode(&info, &bytes, false).unwrap();
        assert_eq!(r.pixels, [4, 5, 6, 255, 1, 2, 3, 255]);
        assert!(!r.transparent);
        assert!(Raster::decode(&info, &bytes[..7], false).is_none());
        info[8..12].copy_from_slice(&(-2i32).to_le_bytes());
        info[14] = 32;
        let bytes = [64, 16, 200, 128, 2, 3, 4, 0];
        let r = Raster::decode(&info, &bytes, true).unwrap();
        assert_eq!(r.pixels, [128, 32, 255, 128, 0, 0, 0, 0]);
        assert!(r.transparent);
        info[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
        assert!(Raster::decode(&info, &bytes, true).is_none());
    }

    #[test]
    fn png_chunks_must_fit_and_describe_the_requested_rgb_image() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (tag, data) in [
            (b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 2, 8, 2, 0, 0, 0][..]),
            (b"IDAT", &[4, 5]),
            (b"IDAT", &[6]),
            (b"IEND", &[]),
        ] {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(tag);
            png.extend_from_slice(data);
            png.extend_from_slice(&[0; 4]);
        }
        let mut result = Vec::new();
        assert_eq!(
            png_data(&png, 1, 2, |part| result.extend_from_slice(part)),
            Some(3)
        );
        assert_eq!(result, [4, 5, 6]);
        for len in 0..png.len() {
            assert_eq!(png_data(&png[..len], 1, 2, |_| {}), None);
        }
        assert_eq!(png_data(&png, 2, 1, |_| {}), None);
        png[33..37].fill(255);
        assert_eq!(png_data(&png, 1, 2, |_| {}), None);
    }

    #[test]
    fn fixed_deflate_preserves_block_headers_and_checksum() {
        assert_eq!(
            Deflater::new().block(b"abc", true),
            [75, 76, 74, 6, 0, 2, 77, 1, 39]
        );
        assert_eq!(Deflater::new().block(b"", true), [3, 0, 0, 0, 0, 1]);
        let block = vec![b'x'; BLOCK_BYTES];
        let mut encoder = Deflater::new();
        let first = encoder.block(&block, false).to_vec();
        assert_eq!(first[0] & 7, 2);
        assert!(first.len() < 512);
        let end = encoder.block(b"abc", true);
        let (mut a, mut b) = (1u32, 0u32);
        for &ch in block.iter().chain(b"abc") {
            a = (a + u32::from(ch)) % 65521;
            b = (b + a) % 65521;
        }
        assert!(end.ends_with(&((b << 16) | a).to_be_bytes()));
    }

    #[test]
    fn zero_rotation_keeps_the_original_pdf_matrix_signs() {
        let sn = sin(font_angle(0));
        assert_eq!(format!("{sn:.7} {:.7}", -sn), "0.0000000 -0.0000000");
        assert!(font_angle(i32::MIN).is_finite());
    }

    #[test]
    fn paper_label_measurement_stops_at_the_original_limit() {
        for len in [255, 256, 257, 65536, 65537] {
            let text = std::ffi::CString::new(vec![b'a'; len]).unwrap();
            let expected = if len > 65536 {
                360.0
            } else {
                label_width(&mut vec![97; len], false, true)
            };
            assert_eq!(paper_width(&text, false, true), expected);
        }
    }

    #[test]
    fn escaped_pdf_strings_cross_buffer_boundaries() {
        let mut bytes = vec![0; 256];
        bytes.extend_from_slice(b"(\\)\xff");
        let mut encoded = Vec::new();
        encode_pdf_string(&bytes, |chunk| encoded.extend_from_slice(chunk));
        assert_eq!(
            encoded,
            format!(r"({}\(\\\)\377)", r"\000".repeat(256)).as_bytes()
        );
    }

    #[test]
    fn text_offsets_and_surrogates_are_bounded() {
        assert_eq!(record_text(&[0x12345678], 2, 1), Some(&[0x1234u16][..]));
        assert!(record_text(&[0], 1, 1).is_none());
        assert!(record_text(&[0], 2, 2).is_none());
        assert!(record_text(&[0], u32::MAX - 1, 2).is_none());
        assert_eq!(label_width(&mut [0xd83d, 0xde00], false, false), 1.0);
        assert_eq!(
            label_width(&mut [97], false, true),
            label_width(&mut [65], false, false)
        );
    }

    use super::*;
    #[test]
    fn variable_length_points_respect_record_boundaries() {
        let mut words = [0; 11];
        words[6] = 2;
        words[7..].copy_from_slice(&[1, (-3i32) as u32, 4, 5]);
        assert_eq!(
            poly_points(&words, false).unwrap().collect::<Vec<_>>(),
            [(1.0, -3.0), (4.0, 5.0)]
        );
        assert!(poly_points(&words[..10], false).is_none());
        words[7..9].copy_from_slice(&[0xffff0001, 0x0004fffd]);
        assert_eq!(
            poly_points(&words[..9], true).unwrap().collect::<Vec<_>>(),
            [(1.0, -1.0), (-3.0, 4.0)]
        );
        assert!(poly_points(&words[..8], true).is_none());
        words[6] = u32::MAX;
        assert!(poly_points(&words, true).is_none());
    }
}
