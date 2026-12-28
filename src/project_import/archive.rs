//! Reads project archives without extracting them. Every size, offset and
//! name in the file is untrusted, so each one is checked before it is used.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

const MB: u64 = 1024 * 1024;
pub(crate) const MAX_ARCHIVE: u64 = 512 * MB;
pub(crate) const MAX_ENTRY: u64 = 64 * MB;
const MAX_TOTAL: u64 = 1024 * MB;
const MAX_ENTRIES: usize = 8192;
const MAX_DIRECTORY: u64 = 16 * MB;
/// Deflate cannot expand data more than this.
const MAX_RATIO: u64 = 1032;

type Reason = &'static str;
const DAMAGED: Reason = "This file is damaged in the archive.";
const NOT_AN_ARCHIVE: Reason =
    "Could not read this project. Choose a complete .caproj archive up to 512 MB.";

#[derive(Debug)]
pub(crate) struct Entry {
    /// The name with forward slashes. Display text only when `problem` is set.
    pub(crate) path: String,
    pub(crate) size: u64,
    /// Why this entry cannot be read.
    pub(crate) problem: Option<Reason>,
    pub(crate) crc: u32,
    raw: Vec<u8>,
    packed: u64,
    offset: u64,
    method: u16,
}

impl Entry {
    pub(crate) fn leaf(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or("")
    }

    /// The lower case extension without its dot.
    pub(crate) fn extension(&self) -> String {
        let leaf = self.leaf();
        leaf.rsplit_once('.')
            .map_or(String::new(), |(_, ext)| ext.to_lowercase())
    }
}

pub(crate) struct Archive<R = File> {
    source: R,
    length: u64,
    pub(crate) entries: Vec<Entry>,
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn read_at(source: &mut (impl Read + Seek), at: u64, len: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).ok()?;
    bytes.resize(len, 0);
    source.seek(SeekFrom::Start(at)).ok()?;
    source.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// Device names keep their meaning with any extension.
fn device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit())
}

/// Names never become output paths directly. An unsafe one is still a sign
/// of a damaged or hostile archive, so its contents are not used at all.
fn unsafe_name(path: &str) -> bool {
    path.len() > 1024
        || path.split('/').any(|part| {
            part.is_empty()
                || part.ends_with(['.', ' '])
                || part.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
                || device(part)
        })
}

impl Archive<File> {
    pub(crate) fn open(path: &std::path::Path) -> Result<Self, Reason> {
        let file = File::open(path).map_err(|_| NOT_AN_ARCHIVE)?;
        if !file.metadata().is_ok_and(|info| info.is_file()) {
            return Err(NOT_AN_ARCHIVE);
        }
        Self::read_index(file)
    }
}

impl<R: Read + Seek> Archive<R> {
    pub(crate) fn read_index(mut source: R) -> Result<Self, Reason> {
        let length = source.seek(SeekFrom::End(0)).map_err(|_| NOT_AN_ARCHIVE)?;
        if !(22..=MAX_ARCHIVE).contains(&length) {
            return Err(NOT_AN_ARCHIVE);
        }
        let tail_len = length.min(22 + 65_535);
        let tail = read_at(&mut source, length - tail_len, tail_len as usize)
            .ok_or(NOT_AN_ARCHIVE)?;
        // The comment must end the file, so a stray signature is not taken.
        let end = (0..=tail.len() - 22)
            .rev()
            .find(|&i| {
                tail[i..].starts_with(b"PK\x05\x06")
                    && word(&tail, i + 20).is_some_and(|n| i + 22 + usize::from(n) == tail.len())
            })
            .ok_or(NOT_AN_ARCHIVE)?;
        let field = |at| word(&tail, end + at).unwrap_or(u16::MAX);
        let count = usize::from(field(10));
        if field(4) != 0 || field(6) != 0 || usize::from(field(8)) != count {
            return Err("This project is split over several archives. Export it as one file.");
        }
        if count > MAX_ENTRIES {
            return Err("This project has more than 8,192 files. Export a smaller project.");
        }
        let size = u64::from(long(&tail, end + 12).unwrap_or(u32::MAX));
        let start = u64::from(long(&tail, end + 16).unwrap_or(u32::MAX));
        if size > MAX_DIRECTORY || start + size > length - tail_len + end as u64 {
            return Err(NOT_AN_ARCHIVE);
        }
        let list = read_at(&mut source, start, size as usize).ok_or(NOT_AN_ARCHIVE)?;
        let mut entries = Vec::with_capacity(count);
        let mut names = HashMap::new();
        let mut total = 0u64;
        let mut at = 0;
        for _ in 0..count {
            let row = list
                .get(at..)
                .filter(|row| row.len() >= 46 && row.starts_with(b"PK\x01\x02"))
                .ok_or(NOT_AN_ARCHIVE)?;
            let short = |at| usize::from(word(row, at).unwrap_or(0));
            let number = |at| u64::from(long(row, at).unwrap_or(0));
            let next = 46 + short(28) + short(30) + short(32);
            let raw = row.get(46..46 + short(28)).ok_or(NOT_AN_ARCHIVE)?;
            if next > row.len() {
                return Err(NOT_AN_ARCHIVE);
            }
            at += next;
            let path = String::from_utf8_lossy(raw).replace('\\', "/");
            if path.ends_with('/') && number(24) == 0 {
                continue;
            }
            let (flags, method) = (short(8), short(10) as u16);
            let (packed, size, offset) = (number(20), number(24), number(42));
            let absolute = u64::from(u32::MAX);
            let mut problem = if unsafe_name(&path) {
                Some("The name in the archive is not safe, so this file was left out.")
            } else if flags & 0x2041 != 0 {
                Some("This file is encrypted.")
            } else if packed == absolute || size == absolute || offset == absolute {
                Some("This file is too large to import.")
            } else if !matches!(method, 0 | 8) {
                Some("This file uses a compression method that is not supported.")
            } else if size > MAX_ENTRY {
                Some("This file is over the 64 MB limit for one file.")
            } else if offset + packed > start
                || method == 0 && packed != size
                || size > packed.saturating_mul(MAX_RATIO).saturating_add(64)
            {
                Some(DAMAGED)
            } else {
                None
            };
            if problem.is_none() {
                total += size;
                if total > MAX_TOTAL {
                    return Err("This project unpacks to more than 1 GB. Export a smaller project.");
                }
                if names.insert(path.to_lowercase(), entries.len()).is_some() {
                    problem = Some("Another file in the archive has the same name. The first one is used.");
                }
            }
            entries.push(Entry {
                path,
                size,
                problem,
                crc: number(16) as u32,
                raw: raw.to_vec(),
                packed,
                offset,
                method,
            });
        }
        Ok(Self {
            source,
            length,
            entries,
        })
    }

    /// The complete, checked contents of one entry.
    pub(crate) fn read(&mut self, index: usize) -> Result<Vec<u8>, Reason> {
        let entry = self.entries.get(index).ok_or(DAMAGED)?;
        if let Some(problem) = entry.problem {
            return Err(problem);
        }
        // The local header repeats the name. Its own size fields can be
        // blank, so only the directory's sizes are used.
        let head = read_at(&mut self.source, entry.offset, 30).ok_or(DAMAGED)?;
        let names = u64::from(word(&head, 26).unwrap_or(0));
        let extra = u64::from(word(&head, 28).unwrap_or(0));
        let data = entry.offset + 30 + names + extra;
        if !head.starts_with(b"PK\x03\x04")
            || names != entry.raw.len() as u64
            || data + entry.packed > self.length
        {
            return Err(DAMAGED);
        }
        let name = read_at(&mut self.source, entry.offset + 30, names as usize);
        if name.as_deref() != Some(&entry.raw) {
            return Err(DAMAGED);
        }
        let packed = read_at(&mut self.source, data, entry.packed as usize).ok_or(DAMAGED)?;
        let bytes = if entry.method == 0 {
            packed
        } else {
            inflate(&packed, entry.size as usize).ok_or(DAMAGED)?
        };
        if bytes.len() as u64 != entry.size || crc32(&bytes) != entry.crc {
            return Err(DAMAGED);
        }
        Ok(bytes)
    }
}

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    const TABLES: [[u32; 256]; 4] = {
        let mut t = [[0u32; 256]; 4];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
                bit += 1;
            }
            t[0][i] = c;
            i += 1;
        }
        let mut n = 1;
        while n < 4 {
            let mut i = 0;
            while i < 256 {
                let c = t[n - 1][i];
                t[n][i] = (c >> 8) ^ t[0][(c & 255) as usize];
                i += 1;
            }
            n += 1;
        }
        t
    };
    let mut crc = !0u32;
    let mut groups = bytes.chunks_exact(4);
    for group in &mut groups {
        crc ^= u32::from_le_bytes([group[0], group[1], group[2], group[3]]);
        crc = TABLES[3][(crc & 255) as usize]
            ^ TABLES[2][(crc >> 8 & 255) as usize]
            ^ TABLES[1][(crc >> 16 & 255) as usize]
            ^ TABLES[0][(crc >> 24) as usize];
    }
    for &b in groups.remainder() {
        crc = (crc >> 8) ^ TABLES[0][((crc ^ u32::from(b)) & 255) as usize];
    }
    !crc
}

/// Bits in the order that deflate packs them, with zeros after the end.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
    hold: u64,
    count: u32,
    /// Zero bits supplied past the end of the input.
    borrowed: u32,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.count <= 56 {
            let next = match self.bytes.get(self.at) {
                Some(&b) => u64::from(b),
                None => {
                    self.borrowed = self.borrowed.saturating_add(8);
                    0
                }
            };
            self.at += 1;
            self.hold |= next << self.count;
            self.count += 8;
        }
    }

    /// Up to 32 bits.
    fn take(&mut self, n: u32) -> u32 {
        if self.count < n {
            self.fill();
        }
        let value = (self.hold & ((1u64 << n) - 1)) as u32;
        self.hold >>= n;
        self.count -= n;
        value
    }

    fn overrun(&self) -> bool {
        self.borrowed > self.count
    }
}

/// A canonical code. Short codes are found in one step, others by length.
struct Codes {
    fast: Vec<u16>,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

const FAST: u32 = 10;

impl Codes {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &n in lengths {
            counts[usize::from(n)] += 1;
        }
        counts[0] = 0;
        let mut left = 1i32;
        for &n in &counts[1..] {
            left = left * 2 - i32::from(n);
            if left < 0 {
                return None;
            }
        }
        // Only a code with one symbol may leave part of its range unused.
        let used: u16 = counts.iter().sum();
        if left > 0 && used > 1 {
            return None;
        }
        let mut offsets = [0u16; 16];
        let mut first = [0u32; 16];
        for n in 1..16 {
            offsets[n] = offsets[n - 1] + counts[n - 1];
            first[n] = (first[n - 1] + u32::from(counts[n - 1])) << 1;
        }
        let mut symbols = vec![0; usize::from(used)];
        let mut fast = vec![0u16; 1 << FAST];
        for (symbol, &n) in lengths.iter().enumerate().filter(|(_, &n)| n > 0) {
            let len = usize::from(n);
            symbols[usize::from(offsets[len])] = symbol as u16;
            offsets[len] += 1;
            let code = first[len];
            first[len] += 1;
            if u32::from(n) <= FAST {
                let low = (code.reverse_bits() >> (32 - u32::from(n))) as usize;
                for slot in fast[low..].iter_mut().step_by(1 << n) {
                    *slot = (symbol as u16) << 4 | u16::from(n);
                }
            }
        }
        Some(Self {
            fast,
            counts,
            symbols,
        })
    }

    fn next(&self, bits: &mut Bits<'_>) -> Option<usize> {
        if bits.count < 15 {
            bits.fill();
        }
        let hit = self.fast[(bits.hold & ((1 << FAST) - 1)) as usize];
        if hit != 0 {
            bits.take(u32::from(hit & 15));
            return Some(usize::from(hit >> 4));
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for n in 1..16 {
            code |= (bits.hold >> (n - 1) & 1) as i32;
            let count = i32::from(self.counts[n]);
            if code - count < first {
                bits.take(n as u32);
                return self
                    .symbols
                    .get(usize::try_from(index + code - first).ok()?)
                    .map(|&s| usize::from(s));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

/// Expand deflated data that must produce exactly `size` bytes.
pub(crate) fn inflate(input: &[u8], size: usize) -> Option<Vec<u8>> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(size).ok()?;
    let mut bits = Bits {
        bytes: input,
        at: 0,
        hold: 0,
        count: 0,
        borrowed: 0,
    };
    loop {
        let last = bits.take(1) == 1;
        let codes = match bits.take(2) {
            0 => {
                bits.take(bits.count % 8);
                let len = bits.take(16);
                if len != !bits.take(16) & 0xffff || out.len() + len as usize > size {
                    return None;
                }
                // Whole bytes that were read ahead go back to the input.
                let start = bits.at.checked_sub(bits.count as usize / 8)?;
                let end = start + len as usize;
                out.extend_from_slice(input.get(start..end)?);
                (bits.at, bits.hold, bits.count, bits.borrowed) = (end, 0, 0, 0);
                None
            }
            1 => {
                let mut lengths = [8u8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                // Two of the 32 distance codes are never valid.
                Some((Codes::new(&lengths)?, Codes::new(&[5; 32])?))
            }
            2 => {
                let literals = bits.take(5) as usize + 257;
                let distances = bits.take(5) as usize + 1;
                let used = bits.take(4) as usize + 4;
                if literals > 286 || distances > 30 {
                    return None;
                }
                let mut lengths = [0u8; 19];
                for &i in &ORDER[..used] {
                    lengths[i] = bits.take(3) as u8;
                }
                let table = Codes::new(&lengths)?;
                let mut lengths = Vec::with_capacity(320);
                while lengths.len() < literals + distances {
                    let (value, count) = match table.next(&mut bits)? {
                        n @ 0..=15 => (n as u8, 1),
                        16 => (*lengths.last()?, 3 + bits.take(2)),
                        17 => (0, 3 + bits.take(3)),
                        _ => (0, 11 + bits.take(7)),
                    };
                    lengths.extend(std::iter::repeat_n(value, count as usize));
                }
                if lengths.len() != literals + distances || lengths[256] == 0 {
                    return None;
                }
                Some((
                    Codes::new(&lengths[..literals])?,
                    Codes::new(&lengths[literals..])?,
                ))
            }
            _ => return None,
        };
        if let Some((literals, distances)) = codes {
            expand(&mut bits, &literals, &distances, &mut out, size)?;
        }
        if bits.overrun() {
            return None;
        }
        if last {
            return (out.len() == size).then_some(out);
        }
    }
}

fn expand(
    bits: &mut Bits<'_>,
    literals: &Codes,
    distances: &Codes,
    out: &mut Vec<u8>,
    size: usize,
) -> Option<()> {
    const BASES: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    loop {
        let symbol = literals.next(bits)?;
        if symbol < 256 {
            if out.len() == size {
                return None;
            }
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Some(());
        }
        let i = symbol - 257;
        let extra = if (8..28).contains(&i) { i / 4 - 1 } else { 0 };
        let len = usize::from(*BASES.get(i)?) + bits.take(extra as u32) as usize;
        let d = distances.next(bits)?;
        let distance = match d {
            0..=3 => d + 1,
            4..=29 => {
                let extra = d / 2 - 1;
                ((2 + d % 2) << extra) + 1 + bits.take(extra as u32) as usize
            }
            _ => return None,
        };
        if distance > out.len() || out.len() + len > size || bits.overrun() {
            return None;
        }
        let from = out.len() - distance;
        if distance >= len {
            out.extend_from_within(from..from + len);
        } else {
            for k in 0..len {
                out.push(out[from + k]);
            }
        }
    }
}

/// Builds archives for tests. Nothing in the app writes a project archive.
#[cfg(test)]
pub(crate) mod fixture {
    use super::crc32;

    #[derive(Default)]
    pub(crate) struct Builder {
        bytes: Vec<u8>,
        list: Vec<u8>,
        count: u16,
    }

    impl Builder {
        pub(crate) fn raw(
            &mut self,
            name: &str,
            method: u16,
            packed: &[u8],
            size: u32,
            crc: u32,
        ) -> &mut Self {
            let offset = self.bytes.len() as u32;
            let mut common = Vec::new();
            common.extend(20u16.to_le_bytes());
            common.extend(0u16.to_le_bytes());
            common.extend(method.to_le_bytes());
            common.extend([0; 4]);
            common.extend(crc.to_le_bytes());
            common.extend((packed.len() as u32).to_le_bytes());
            common.extend(size.to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend(0u16.to_le_bytes());
            self.bytes.extend(b"PK\x03\x04");
            self.bytes.extend(&common);
            self.bytes.extend(name.as_bytes());
            self.bytes.extend(packed);
            self.list.extend(b"PK\x01\x02");
            self.list.extend(20u16.to_le_bytes());
            self.list.extend(&common);
            self.list.extend([0; 10]);
            self.list.extend(offset.to_le_bytes());
            self.list.extend(name.as_bytes());
            self.count += 1;
            self
        }

        pub(crate) fn stored(&mut self, name: &str, data: &[u8]) -> &mut Self {
            self.raw(name, 0, data, data.len() as u32, crc32(data))
        }

        pub(crate) fn finish(&self) -> Vec<u8> {
            let mut out = self.bytes.clone();
            let start = out.len() as u32;
            out.extend(&self.list);
            out.extend(b"PK\x05\x06\0\0\0\0");
            out.extend(self.count.to_le_bytes());
            out.extend(self.count.to_le_bytes());
            out.extend((self.list.len() as u32).to_le_bytes());
            out.extend(start.to_le_bytes());
            out.extend([0; 2]);
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::Builder;
    use super::*;
    use std::io::Cursor;

    fn open(bytes: Vec<u8>) -> Result<Archive<Cursor<Vec<u8>>>, Reason> {
        Archive::read_index(Cursor::new(bytes))
    }

    // Raw deflate streams made once with a standard compressor.
    const FIXED: &[u8] = &[0x4b, 0x4c, 0x4a, 0x4e, 0x04, 0x23, 0x00];

    #[test]
    fn checksums_match_the_standard_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn inflates_stored_and_fixed_blocks() {
        assert_eq!(inflate(FIXED, 9).as_deref(), Some(&b"abcabcabc"[..]));
        let stored = [1, 3, 0, 0xfc, 0xff, b'x', b'y', b'z'];
        assert_eq!(inflate(&stored, 3).as_deref(), Some(&b"xyz"[..]));
        // A stored block followed by another block.
        let mut two = vec![0, 2, 0, 0xfd, 0xff, b'h', b'i'];
        two.extend(stored);
        assert_eq!(inflate(&two, 5).as_deref(), Some(&b"hixyz"[..]));
    }

    #[test]
    fn damaged_streams_never_exceed_the_declared_size() {
        assert!(inflate(FIXED, 8).is_none());
        assert!(inflate(FIXED, 10).is_none());
        for cut in 0..FIXED.len() - 1 {
            assert!(inflate(&FIXED[..cut], 9).is_none(), "{cut}");
        }
        // A back reference before the start, and a reserved block type.
        assert!(inflate(&[0x03, 0x02, 0x00], 3).is_none());
        assert!(inflate(&[0x07, 0, 0], 0).is_none());
        let mut seed = 7u32;
        for _ in 0..4000 {
            let junk: Vec<u8> = (0..40)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 24) as u8
                })
                .collect();
            assert!(inflate(&junk, 64).is_none_or(|out| out.len() == 64));
        }
    }

    #[test]
    fn reads_entries_and_rejects_bad_ones() {
        let mut zip = Builder::default();
        zip.stored("Projects/A/One.plan", b"one")
            .raw("a.txt", 8, FIXED, 9, crc32(b"abcabcabc"))
            .raw("bad.txt", 0, b"data", 4, 1)
            .raw("short.txt", 8, &FIXED[..5], 9, crc32(b"abcabcabc"))
            .stored("../up.plan", b"x")
            .stored("/root.plan", b"x")
            .stored("C:/disk.plan", b"x")
            .stored("a\\..\\b.plan", b"x")
            .stored("nul.plan", b"x")
            .stored("projects/a/ONE.PLAN", b"two")
            .raw("bomb.plan", 8, FIXED, 60_000_000, 0)
            .raw("odd.bin", 12, b"x", 1, 0)
            .stored("folder/", b"");
        let mut archive = open(zip.finish()).unwrap();
        assert_eq!(archive.entries.len(), 12);
        assert_eq!(archive.read(0).unwrap(), b"one");
        assert_eq!(archive.read(1).unwrap(), b"abcabcabc");
        for i in 2..12 {
            assert!(archive.read(i).is_err(), "{}", archive.entries[i].path);
        }
        let named = archive.entries.iter().filter(|e| {
            e.problem.is_some_and(|p| p.contains("not safe"))
        });
        assert_eq!(named.count(), 5);
        assert!(archive.entries[9].problem.unwrap().contains("same name"));
        assert_eq!(archive.entries[0].leaf(), "One.plan");
        assert_eq!(archive.entries[9].extension(), "plan");
        assert!(archive.read(99).is_err());
    }

    #[test]
    fn damaged_archives_give_a_reason() {
        let mut zip = Builder::default();
        zip.stored("one.plan", b"one");
        let good = zip.finish();
        for cut in 0..good.len() {
            assert!(open(good[..cut].to_vec()).is_err());
        }
        for i in 0..good.len() {
            let mut bytes = good.clone();
            bytes[i] ^= 0xff;
            if let Ok(mut archive) = open(bytes) {
                for k in 0..archive.entries.len() {
                    let _ = archive.read(k);
                }
            }
        }
        let mut many = Builder::default();
        for i in 0..=MAX_ENTRIES {
            many.stored(&format!("{i}"), b"");
        }
        assert!(open(many.finish()).err().unwrap().contains("8,192"));
    }

    #[test]
    fn total_size_is_capped_before_anything_is_unpacked() {
        let packed = vec![0u8; 70_000];
        let mut zip = Builder::default();
        for i in 0..17 {
            zip.raw(&format!("{i}.hdr"), 8, &packed, 64 * MB as u32, 0);
        }
        assert!(open(zip.finish()).err().unwrap().contains("1 GB"));
    }
}
