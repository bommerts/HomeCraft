//! Import of preferences, templates and materials from an earlier profile.
//!
//! The earlier editor kept its data in two Chromium LevelDB stores. Everything
//! read from that profile is untrusted, so the reader up to `read_store` is
//! safe Rust: files are std handles, records are checked slices and retained
//! values are owned buffers. The only unsafe call there is the read-only
//! `GetFileAttributesW` folder check.
//!
//! Import works on independent, owned trees. Only the native ABI, plan
//! migration and access to the live editor require unsafe operations.
use crate::files::wide_units;
use crate::*;
use std::borrow::Cow;
use std::ffi::{CStr, CString, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt};

const PROFILE_MB: usize = 1048576;
const MAX_RECORD: usize = 35651584;
const MAX_SCAN: usize = 268435456;
const MAX_FILES: usize = 2048;
const LOG_BLOCK: usize = 32768;
const KEY_LIMIT: usize = 1024;
const TEXT_LIMIT: usize = 32 * PROFILE_MB;
const RETAINED_LIMIT: usize = 64 * PROFILE_MB;
const PATH_UNITS: usize = 1024;
const MAX_DATABASES: usize = 16;
const MAX_ENTRIES: u32 = 2000000;
const TABLE_MAGIC: u64 = 15800726617472432983;
const FILE_DIRECTORY: u32 = 16;
const FILE_REPARSE: u32 = 1024;
const OPEN_REPARSE_POINT: u32 = 2097152;
const SHARE_READ: u32 = 1;
const NOT_FOUND: i32 = 2;

const LOCAL_KEYS: [&CStr; 6] = [
    c"prefs",
    c"user-materials",
    c"my-defaults",
    c"idb:templates",
    c"templates",
    c"toolbar-last-used",
];

/// CRC-32C, as used by LevelDB for log records and table blocks.
const CRC: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            c = (c >> 1) ^ (if (c & 1) != 0 { 2197175160 } else { 0 });
            j += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// The masked checksum LevelDB stores, optionally led by a record type.
fn masked_crc(lead: Option<u8>, data: &[u8]) -> u32 {
    let crc = !lead.iter().chain(data).fold(u32::MAX, |crc, &b| {
        (crc >> 8) ^ CRC[((crc ^ u32::from(b)) & 255) as usize]
    });
    crc.rotate_right(15).wrapping_add(2726488792)
}

/// Little-endian integer of at most eight bytes.
fn little(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, &b| (value << 8) | u64::from(b))
}

fn take<'a>(s: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if n > s.len() {
        return None;
    }
    let (head, tail) = s.split_at(n);
    *s = tail;
    Some(head)
}

fn byte(s: &mut &[u8]) -> Option<u8> {
    let (&b, tail) = s.split_first()?;
    *s = tail;
    Some(b)
}

fn varint(s: &mut &[u8]) -> Option<u64> {
    let mut n = 0u64;
    for shift in (0..=63).step_by(7) {
        let b = byte(s)?;
        if shift == 63 && b > 1 {
            return None;
        }
        n |= u64::from(b & 127) << shift;
        if (b & 128) == 0 {
            return Some(n);
        }
    }
    None
}

fn read_span<'a>(s: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = varint(s)?;
    if n > s.len() as u64 {
        return None;
    }
    take(s, n as usize)
}

fn tag_is(s: &mut &[u8], tag: u8) -> bool {
    let found = s.first() == Some(&tag);
    if found {
        *s = &s[1..];
    }
    found
}

/// Compare big-endian UTF-16 key text with an ASCII name.
fn wide_key(s: &[u8], name: &[u8]) -> bool {
    s.len() == name.len() * 2
        && s.chunks_exact(2)
            .zip(name)
            .all(|(unit, &b)| unit[0] == 0 && unit[1] == b)
}

// Allocation failure skips the profile instead of ending the editor.
fn zeroed_bytes(n: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(n).ok()?;
    bytes.resize(n, 0);
    Some(bytes)
}

fn copy_bytes(data: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(data.len()).ok()?;
    bytes.extend_from_slice(data);
    Some(bytes)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Join a folder and a name, within the path length the editor supports.
fn path_part(base: &[u16], name: &[u16]) -> Option<Vec<u16>> {
    if base.is_empty()
        || name.is_empty()
        || base.len().checked_add(name.len())?.checked_add(2)? > PATH_UNITS
    {
        return None;
    }
    Some([base, &[92u16][..], name].concat())
}

/// A real folder below `base`. Links and junctions are never followed.
fn profile_folder(base: &[u16], name: &[u16]) -> Option<Vec<u16>> {
    let path = path_part(base, name)?;
    let text: Vec<u16> = path.iter().copied().chain([0]).collect();
    // SAFETY: the path is terminated, outlives the call and is only read.
    let flags = unsafe { GetFileAttributesW(text.as_ptr().cast_mut()) };
    ((flags & (FILE_DIRECTORY | FILE_REPARSE)) == FILE_DIRECTORY).then_some(path)
}

/// A bounded regular file, closed when dropped.
struct Source {
    file: std::fs::File,
    size: usize,
}

fn open_source(base: &[u16], name: &[u16], share: u32, limit: usize) -> io::Result<Source> {
    let path = path_part(base, name).ok_or(io::ErrorKind::InvalidInput)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(share)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(OsString::from_wide(&path))?;
    let info = file.metadata()?;
    if (info.file_attributes() & (FILE_DIRECTORY | FILE_REPARSE)) != 0
        || info.file_size() > limit as u64
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Source {
        file,
        size: info.file_size() as usize,
    })
}

/// The newest write seen for one key. A deletion keeps only its sequence.
#[derive(Default)]
struct Value {
    sequence: u64,
    data: Vec<u8>,
}

#[derive(Default)]
struct TemplateDb {
    number: u64,
    name: Value,
    store: Value,
    templates: Value,
    blob: Value,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Slot {
    DatabaseId,
    Local(usize),
    Name(usize),
    Store(usize),
    Templates(usize),
    Blob(usize),
}

#[derive(Clone, Copy)]
struct Block {
    offset: usize,
    size: usize,
}

fn handle(s: &mut &[u8], limit: usize) -> Option<Block> {
    let start = varint(s)?;
    let size = varint(s)?;
    if start > limit as u64 || size > MAX_RECORD as u64 || size + 5 > limit as u64 - start {
        return None;
    }
    Some(Block {
        offset: start as usize,
        size: size as usize,
    })
}

/// One prefix-compressed table entry: shared key length, key suffix, value.
fn block_entry<'a>(s: &mut &'a [u8], prefix: usize) -> Option<(usize, &'a [u8], &'a [u8])> {
    let common = varint(s).filter(|&n| n <= prefix as u64)?;
    let tail = varint(s).filter(|&n| n <= MAX_RECORD as u64)?;
    let n = varint(s).filter(|&n| n <= MAX_RECORD as u64)?;
    let suffix = take(s, tail as usize)?;
    let value = take(s, n as usize)?;
    Some((common as usize, suffix, value))
}

fn local_slot(key: &[u8]) -> Option<Slot> {
    let rest = key.strip_prefix(b"_file://\0")?;
    let (&encoding, rest) = rest.split_first()?;
    let name: Cow<[u8]> = match encoding {
        0 => {
            if rest.len() % 2 != 0
                || rest.len() / 2 > 128
                || rest.chunks_exact(2).any(|unit| unit[1] != 0)
            {
                return None;
            }
            Cow::Owned(rest.chunks_exact(2).map(|unit| unit[0]).collect())
        }
        1 => Cow::Borrowed(rest),
        _ => return None,
    };
    let name = name.strip_prefix(b"house-designer:")?;
    LOCAL_KEYS
        .iter()
        .position(|known| known.to_bytes() == name)
        .map(Slot::Local)
}

// Decode only JSON strings written by Open Architect. A structured clone
// containing an object, script, file handle or arbitrary blob is ineligible.

/// Convert stored text to UTF-8. Lone surrogates make the text unreadable.
fn decode_text(s: &[u8], encoding: u8) -> Option<Cow<'_, [u8]>> {
    if s.is_empty() || s.len() > TEXT_LIMIT {
        return None;
    }
    if encoding == b'S' {
        return Some(Cow::Borrowed(s));
    }
    let text: String = if encoding == b'c' || encoding == 0 {
        if s.len() % 2 != 0 {
            return None;
        }
        let units = s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        char::decode_utf16(units).collect::<Result<_, _>>().ok()?
    } else {
        s.iter().map(|&b| char::from(b)).collect()
    };
    (!text.is_empty() && text.len() <= TEXT_LIMIT).then(|| Cow::Owned(text.into_bytes()))
}

/// The single string of a serialized value, with its encoding tag.
fn clone_string(mut s: &[u8]) -> Option<(&[u8], u8)> {
    if !tag_is(&mut s, 255) {
        return None;
    }
    varint(&mut s)?;
    if tag_is(&mut s, 254) {
        let trailer = take(&mut s, 12)?;
        if little(&trailer[..8]) != 0 || little(&trailer[8..]) != 0 {
            return None;
        }
    }
    if tag_is(&mut s, 255) {
        varint(&mut s)?;
    }
    while tag_is(&mut s, 0) {}
    let encoding = byte(&mut s)?;
    if !matches!(encoding, b'"' | b'c' | b'S') {
        return None;
    }
    let content = read_span(&mut s)?;
    // One padding byte may follow the text.
    tag_is(&mut s, 0);
    s.is_empty().then_some((content, encoding))
}

/// Reads one LevelDB store within fixed budgets for I/O, expansion and memory.
#[derive(Default)]
struct Reader {
    io: usize,
    expanded: usize,
    retained: usize,
    entries: u32,
    indexed: bool,
    local: [Value; 6],
    database_id: Value,
    db: Vec<TemplateDb>,
    log: u64,
    previous: u64,
    tables: Vec<u64>,
}

impl Reader {
    fn new(indexed: bool) -> Self {
        Self {
            indexed,
            ..Self::default()
        }
    }

    fn value_mut(&mut self, slot: Slot) -> &mut Value {
        match slot {
            Slot::DatabaseId => &mut self.database_id,
            Slot::Local(i) => &mut self.local[i],
            Slot::Name(i) => &mut self.db[i].name,
            Slot::Store(i) => &mut self.db[i].store,
            Slot::Templates(i) => &mut self.db[i].templates,
            Slot::Blob(i) => &mut self.db[i].blob,
        }
    }

    fn keep_value(&mut self, slot: Slot, seq: u64, value: &[u8]) -> bool {
        let kept = self.value_mut(slot);
        if seq <= kept.sequence {
            return true;
        }
        let freed = std::mem::take(kept).data.len();
        self.retained -= freed;
        if value.len() > MAX_RECORD || value.len() + self.retained > RETAINED_LIMIT {
            return false;
        }
        let Some(data) = copy_bytes(value) else {
            return false;
        };
        self.retained += data.len();
        *self.value_mut(slot) = Value {
            sequence: seq,
            data,
        };
        true
    }

    // Chromium stores the database, object store and index IDs in the key prefix.
    // Require the named database and store before decoding a template string.
    fn template_slot(&mut self, key: &[u8]) -> Option<Slot> {
        let sizes = usize::from(*key.first()?);
        let (a, b, c) = (1 + (sizes >> 5), 1 + ((sizes >> 2) & 7), 1 + (sizes & 3));
        if key.len() <= 1 + a + b + c {
            return None;
        }
        let mut k = &key[1..];
        let db = little(take(&mut k, a)?);
        let store = little(take(&mut k, b)?);
        let index = little(take(&mut k, c)?);
        if db > i64::MAX as u64 {
            return None;
        }
        if db == 0 {
            let mapping = store == 0
                && index == 0
                && byte(&mut k) == Some(201)
                && varint(&mut k) == Some(9)
                && take(&mut k, 18).is_some_and(|origin| wide_key(origin, b"file__0@1"))
                && varint(&mut k) == Some(14)
                && wide_key(k, b"house-designer");
            return mapping.then_some(Slot::DatabaseId);
        }
        let name = store == 0 && index == 0 && k == [1];
        let kv = store == 0 && index == 0 && k == [50, 1, 0];
        if !name
            && !kv
            && (store != 1
                || (index != 1 && index != 3)
                || k.len() != 20
                || k[..2] != [1, 9]
                || !wide_key(&k[2..], b"templates"))
        {
            return None;
        }
        let i = match self.db.iter().position(|d| d.number == db) {
            Some(i) => i,
            None if self.db.len() == MAX_DATABASES => return None,
            None => {
                self.db.push(TemplateDb {
                    number: db,
                    ..TemplateDb::default()
                });
                self.db.len() - 1
            }
        };
        Some(if name {
            Slot::Name(i)
        } else if kv {
            Slot::Store(i)
        } else if index == 1 {
            Slot::Templates(i)
        } else {
            Slot::Blob(i)
        })
    }

    fn entry(&mut self, seq: u64, put: bool, key: &[u8], val: &[u8]) -> bool {
        self.entries += 1;
        if self.entries > MAX_ENTRIES || seq > (u64::MAX >> 8) {
            return false;
        }
        let slot = if self.indexed {
            self.template_slot(key)
        } else {
            local_slot(key)
        };
        let Some(slot) = slot else {
            return true;
        };
        if slot == Slot::DatabaseId && put && (val.is_empty() || val.len() > 8) {
            return false;
        }
        self.keep_value(slot, seq, if put { val } else { &[] })
    }

    /// Fill the whole buffer from the file, charging the I/O budget first.
    fn read_at(&mut self, s: &Source, offset: usize, out: &mut [u8]) -> bool {
        let n = out.len();
        if offset > s.size || n > s.size - offset || n > MAX_SCAN - self.io {
            return false;
        }
        self.io += n;
        let mut done = 0;
        while done < n {
            match s.file.seek_read(&mut out[done..], (offset + done) as u64) {
                Ok(0) | Err(_) => return false,
                Ok(got) => done += got,
            }
        }
        true
    }

    // Follow CURRENT and its version edits. File numbers come from parsed integers,
    // never from paths contained in a record. Obsolete tables must stay obsolete.
    fn version_edit(&mut self, mut s: &[u8]) -> Option<()> {
        while !s.is_empty() {
            match varint(&mut s)? {
                1 => {
                    read_span(&mut s)?;
                }
                tag @ (2 | 3 | 4 | 9) => {
                    let number = varint(&mut s)?;
                    if tag == 2 {
                        self.log = number;
                    }
                    if tag == 9 {
                        self.previous = number;
                    }
                }
                5 => {
                    varint(&mut s)?;
                    read_span(&mut s)?;
                }
                tag @ (6 | 7) => {
                    varint(&mut s)?;
                    let number = varint(&mut s).filter(|&n| n != 0)?;
                    let found = self.tables.iter().position(|&t| t == number);
                    if tag == 6 {
                        if let Some(i) = found {
                            self.tables.swap_remove(i);
                        }
                    } else {
                        if found.is_none() && self.tables.len() == MAX_FILES {
                            return None;
                        }
                        varint(&mut s)?;
                        read_span(&mut s)?;
                        read_span(&mut s)?;
                        if found.is_none() {
                            self.tables.push(number);
                        }
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn batch(&mut self, mut s: &[u8]) -> Option<()> {
        let head = take(&mut s, 12)?;
        let mut seq = little(&head[..8]);
        for _ in 0..little(&head[8..]) as u32 {
            let tag = byte(&mut s).filter(|&tag| tag <= 1)?;
            let key = read_span(&mut s)?;
            let val = if tag != 0 { read_span(&mut s)? } else { &[] };
            if !self.entry(seq, tag == 1, key, val) {
                return None;
            }
            seq = seq.wrapping_add(1);
        }
        s.is_empty().then_some(())
    }

    fn record(&mut self, data: &[u8], manifest: bool) -> bool {
        if manifest {
            self.version_edit(data).is_some()
        } else {
            self.batch(data).is_some()
        }
    }

    /// Parse the records of one log block. `parts` and `pending` carry a
    /// record that continues in the next block.
    fn log_block(
        &mut self,
        block: &[u8],
        last: bool,
        manifest: bool,
        parts: &mut Vec<u8>,
        pending: &mut bool,
    ) -> bool {
        let mut s = block;
        while s.len() >= 7 {
            let check = little(&s[..4]) as u32;
            let length = little(&s[4..6]) as usize;
            let kind = s[6];
            if check == 0 && kind == 0 && length == 0 {
                break;
            }
            s = &s[7..];
            let Some(piece) = take(&mut s, length) else {
                return false;
            };
            if !(1..=4).contains(&kind)
                || *pending != (kind == 3 || kind == 4)
                || check != masked_crc(Some(kind), piece)
                || length > MAX_RECORD - parts.len()
            {
                return false;
            }
            let read = if kind == 1 {
                self.record(piece, manifest)
            } else {
                if parts.try_reserve(length).is_err() {
                    return false;
                }
                parts.extend_from_slice(piece);
                *pending = kind != 4;
                if *pending {
                    continue;
                }
                let read = self.record(parts, manifest);
                parts.clear();
                read
            };
            if !read {
                return false;
            }
        }
        // A short header is only valid as padding at the end of a full block.
        !(last && !s.is_empty() && s.len() < 7 && block.len() < LOG_BLOCK)
    }

    fn scan_log(&mut self, dir: &[u16], name: &[u16], manifest: bool) -> bool {
        let limit = if manifest { 8 * PROFILE_MB } else { MAX_SCAN };
        let Ok(file) = open_source(dir, name, SHARE_READ, limit) else {
            return false;
        };
        if manifest && file.size == 0 {
            return false;
        }
        let Some(mut block) = zeroed_bytes(LOG_BLOCK) else {
            return false;
        };
        let mut parts = Vec::new();
        let mut pending = false;
        for pos in (0..file.size).step_by(LOG_BLOCK) {
            let len = (file.size - pos).min(LOG_BLOCK);
            let last = pos + len == file.size;
            if !self.read_at(&file, pos, &mut block[..len])
                || !self.log_block(&block[..len], last, manifest, &mut parts, &mut pending)
            {
                return false;
            }
        }
        !pending
    }

    // Raw Snappy blocks occur in both tables and serialized template values.
    fn uncompress(&mut self, mut input: &[u8]) -> Option<Vec<u8>> {
        let requested = varint(&mut input)?;
        if requested == 0
            || requested > MAX_RECORD as u64
            || requested > (MAX_SCAN - self.expanded) as u64
        {
            return None;
        }
        let n = requested as usize;
        self.expanded += n;
        let mut out = Vec::new();
        out.try_reserve_exact(n).ok()?;
        while !input.is_empty() && out.len() < n {
            let tag = usize::from(byte(&mut input)?);
            let op = tag & 3;
            let mut len = (tag >> 2) + 1;
            let room = n - out.len();
            if op == 0 {
                if len > 60 {
                    let literal = little(take(&mut input, len - 60)?) + 1;
                    if literal > room as u64 {
                        return None;
                    }
                    len = literal as usize;
                }
                if len > room {
                    return None;
                }
                out.extend_from_slice(take(&mut input, len)?);
            } else {
                let mut back = little(take(&mut input, 1 << (op - 1))?) as usize;
                if op == 1 {
                    len = 4 + ((tag >> 2) & 7);
                    back |= (tag & 224) << 3;
                }
                if back == 0 || back > out.len() || len > room {
                    return None;
                }
                // The source may overlap the bytes being written.
                for _ in 0..len {
                    let b = out[out.len() - back];
                    out.push(b);
                }
            }
        }
        (out.len() == n && input.is_empty()).then_some(out)
    }

    fn load_block(&mut self, file: &Source, b: Block) -> Option<Vec<u8>> {
        let mut data = zeroed_bytes(b.size + 5)?;
        if !self.read_at(file, b.offset, &mut data) {
            return None;
        }
        let (body, check) = data.split_at(b.size + 1);
        if little(check) as u32 != masked_crc(None, body) {
            return None;
        }
        match data[b.size] {
            0 => {
                data.truncate(b.size);
                Some(data)
            }
            1 => self.uncompress(&data[..b.size]),
            _ => None,
        }
    }

    // An index block contains handles for data blocks, never another index.
    fn visit_block(&mut self, file: &Source, block: Block, index: bool) -> bool {
        let Some(data) = self.load_block(file, block) else {
            return false;
        };
        let length = data.len();
        let restarts = if length < 4 {
            0
        } else {
            little(&data[length - 4..]) as usize
        };
        if restarts == 0 || restarts > (length - 4) / 4 {
            return false;
        }
        let mut s = &data[..length - 4 * (restarts + 1)];
        let mut key = [0u8; KEY_LIMIT];
        let mut prefix = 0;
        while !s.is_empty() {
            let Some((common, suffix, mut value)) = block_entry(&mut s, prefix) else {
                return false;
            };
            prefix = common + suffix.len();
            if index {
                let Some(b) = handle(&mut value, block.offset) else {
                    return false;
                };
                if !value.is_empty() || !self.visit_block(file, b, false) {
                    return false;
                }
                continue;
            }
            if common < KEY_LIMIT {
                let n = suffix.len().min(KEY_LIMIT - common);
                key[common..common + n].copy_from_slice(&suffix[..n]);
            }
            // No key of interest is this long, but later keys may share it.
            if prefix > KEY_LIMIT {
                continue;
            }
            if prefix < 8 {
                return false;
            }
            let tag = little(&key[prefix - 8..prefix]);
            if (tag & 255) > 1 || !self.entry(tag >> 8, (tag & 1) != 0, &key[..prefix - 8], value) {
                return false;
            }
        }
        true
    }

    fn table(&mut self, dir: &[u16], number: u64) -> bool {
        let open = |extension: &str| {
            let name = wide(&format!("{number:06}.{extension}"));
            open_source(dir, &name, SHARE_READ, MAX_SCAN)
        };
        let Ok(file) = open("ldb").or_else(|_| open("sst")) else {
            return false;
        };
        let mut footer = [0u8; 48];
        if file.size < footer.len() {
            return false;
        }
        let end = file.size - footer.len();
        if !self.read_at(&file, end, &mut footer) || little(&footer[40..]) != TABLE_MAGIC {
            return false;
        }
        let mut s = &footer[..40];
        let Some(index) = handle(&mut s, end).and_then(|_meta| handle(&mut s, end)) else {
            return false;
        };
        self.visit_block(&file, index, true)
    }

    fn current_version(&mut self, dir: &[u16]) -> bool {
        let Ok(current) = open_source(dir, &wide("CURRENT"), SHARE_READ, 48) else {
            return false;
        };
        let mut data = [0u8; 48];
        let n = current.size;
        if n < 11 || !self.read_at(&current, 0, &mut data[..n]) {
            return false;
        }
        std::mem::drop(current);
        let name = &data[..n - 1];
        if !name.starts_with(b"MANIFEST-")
            || data[n - 1] != b'\n'
            || !name[9..].iter().all(u8::is_ascii_digit)
        {
            return false;
        }
        let manifest: Vec<u16> = name.iter().map(|&b| u16::from(b)).collect();
        if !self.scan_log(dir, &manifest, true) {
            return false;
        }
        for i in 0..self.tables.len() {
            if !self.table(dir, self.tables[i]) {
                return false;
            }
        }
        if path_part(dir, &wide("*.log")).is_none() {
            return false;
        }
        let Ok(listing) = std::fs::read_dir(OsString::from_wide(dir)) else {
            return false;
        };
        let mut files = 0;
        for item in listing {
            let Ok(item) = item else {
                return false;
            };
            let name: Vec<u16> = item.file_name().encode_wide().collect();
            let digits = name.iter().take_while(|&&c| (48..=57).contains(&c)).count();
            let extension = String::from_utf16_lossy(&name[digits..]);
            if digits == 0 || digits > 19 || !extension.eq_ignore_ascii_case(".log") {
                continue;
            }
            // Nineteen digits always fit.
            let number = name[..digits]
                .iter()
                .fold(0u64, |n, &c| n * 10 + u64::from(c - 48));
            if number >= self.log || (number != 0 && number == self.previous) {
                files += 1;
                if files > MAX_FILES || !self.scan_log(dir, &name, false) {
                    return false;
                }
            }
        }
        true
    }

    /// Read a template list which Chromium moved to an external blob file.
    fn template_blob(&mut self, base: &[u16], db: usize, mut reference: &[u8]) -> Option<Vec<u8>> {
        let len = varint(&mut reference).filter(|&n| n != 0 && n <= MAX_RECORD as u64)?;
        if varint(&mut reference)? != 0 || !reference.is_empty() {
            return None;
        }
        let d = &self.db[db];
        let mut meta: &[u8] = &d.blob.data;
        if !tag_is(&mut meta, 0) {
            return None;
        }
        let number = varint(&mut meta).filter(|&n| n != 0 && n <= i64::MAX as u64)?;
        let type_len = varint(&mut meta).filter(|&n| n <= 128)?;
        take(&mut meta, 2 * type_len as usize)?;
        if varint(&mut meta)? != len || !meta.is_empty() {
            return None;
        }
        let blobs = profile_folder(base, &wide("file__0.indexeddb.blob"))?;
        let folder = profile_folder(&blobs, &wide(&format!("{:x}", d.number)))?;
        let group = profile_folder(&folder, &wide(&format!("{:02x}", (number >> 8) & 255)))?;
        let len = len as usize;
        let file = open_source(&group, &wide(&format!("{number:x}")), SHARE_READ, len).ok()?;
        if file.size != len {
            return None;
        }
        let mut data = zeroed_bytes(len)?;
        self.read_at(&file, 0, &mut data).then_some(data)
    }

    /// The stored template list of one database as UTF-8 JSON text.
    fn template_list(&mut self, base: &[u16], db: usize) -> Option<Vec<u8>> {
        // The reader is discarded after decoding, so the value can move out.
        let stored = std::mem::take(&mut self.db[db].templates.data);
        let mut s: &[u8] = &stored;
        varint(&mut s)?;
        let blob;
        let decoded;
        if let Some(reference) = s.strip_prefix(b"\xff\x11\x01") {
            blob = self.template_blob(base, db, reference)?;
            s = &blob;
        }
        if let Some(packed) = s.strip_prefix(b"\xff\x11\x02") {
            decoded = self.uncompress(packed)?;
            s = &decoded;
        }
        let (content, encoding) = clone_string(s)?;
        decode_text(content, encoding).map(Cow::into_owned)
    }

    /// The template list of the current editor database, if it has one.
    /// `Err` means the store was present but could not be understood.
    fn indexed_templates(&mut self, base: &[u16]) -> Result<Option<Vec<u8>>, ()> {
        let mapping = &self.database_id;
        if mapping.sequence != 0 && mapping.data.is_empty() {
            return Ok(None);
        }
        let selected = little(&mapping.data);
        if mapping.sequence != 0 && (selected == 0 || selected > i64::MAX as u64) {
            return Err(());
        }
        let mut current: Option<usize> = None;
        for (i, d) in self.db.iter().enumerate() {
            if !wide_key(&d.store.data, b"kv") {
                continue;
            }
            let named = wide_key(&d.name.data, b"house-designer");
            if selected != 0 {
                if d.number != selected {
                    continue;
                }
                if !d.name.data.is_empty() && !named {
                    return Err(());
                }
                current = Some(i);
                break;
            }
            if named && current.is_none_or(|c| d.name.sequence > self.db[c].name.sequence) {
                current = Some(i);
            }
        }
        match current {
            Some(i) if !self.db[i].templates.data.is_empty() => {
                self.template_list(base, i).map(Some).ok_or(())
            }
            _ => Ok(None),
        }
    }
}

/// Read one store of the profile. Returns the JSON text found for each key
/// and whether everything present could be read. A missing store is complete.
fn read_store(source: &[u16], indexed: bool) -> (Vec<(&'static CStr, Vec<u8>)>, bool) {
    let mut found = Vec::new();
    let [store, folder] = if indexed {
        ["IndexedDB", "file__0.indexeddb.leveldb"]
    } else {
        ["Local Storage", "leveldb"]
    };
    let Some(base) = profile_folder(source, &wide(store)) else {
        return (found, true);
    };
    let Some(dir) = profile_folder(&base, &wide(folder)) else {
        return (found, true);
    };
    // Holding LOCK without sharing fails while the earlier editor is running.
    let _lock = match open_source(&dir, &wide("LOCK"), 0, 4096) {
        Ok(lock) => Some(lock),
        Err(error) if error.raw_os_error() == Some(NOT_FOUND) => None,
        Err(_) => return (found, false),
    };
    let mut r = Reader::new(indexed);
    if !r.current_version(&dir) {
        return (found, false);
    }
    if indexed {
        return match r.indexed_templates(&base) {
            Ok(Some(text)) => {
                found.push((c"idb:templates", text));
                (found, true)
            }
            Ok(None) => (found, true),
            Err(()) => (found, false),
        };
    }
    let mut complete = true;
    for (name, value) in LOCAL_KEYS.into_iter().zip(&r.local) {
        let Some((&encoding, text)) = value.data.split_first() else {
            continue;
        };
        let text = if encoding < 2 {
            decode_text(text, encoding)
        } else {
            None
        };
        match text {
            Some(text) => found.push((name, text.into_owned())),
            None => complete = false,
        }
    }
    (found, complete)
}

/// Accept the shapes written by the earlier editor. Keep complete values
/// even when a different record or store is missing or damaged.
fn store_json(mut result: PlanEdit<'_>, name: &CStr, text: &[u8]) -> bool {
    let list = name == c"user-materials" || name.to_bytes().ends_with(b"templates");
    let Some(value) = json::Owned::from_bytes(text) else {
        return false;
    };
    if value.view().kind() != if list { ARRAY } else { OBJECT } {
        return false;
    }
    result.replace(name, value);
    true
}

fn earlier_profile(source: &[u16]) -> (json::Owned, bool) {
    let mut result = json::Owned::empty_object();
    let mut complete = true;
    for indexed in [false, true] {
        let (found, read) = read_store(source, indexed);
        complete &= read;
        for (name, text) in found {
            complete &= store_json(result.edit(), name, &text);
        }
    }
    (result, !complete)
}

/// # Safety
/// Supply null or a terminated path and null or a writable status flag.
/// The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn read_earlier_profile(source: *mut u16, partial: *mut bool) -> *mut Json {
    let (result, incomplete) = earlier_profile(unsafe { wide_units(source) });
    if !partial.is_null() {
        unsafe { partial.write(incomplete) };
    }
    result.into_raw()
}

// Keep the current undo, recovery, file history and archive policies. Never
// transfer startup requests, window handles or paths into the live session.
const PORTABLE_KEYS: [&CStr; 73] = [
    c"angleSnaps",
    c"angleStep",
    c"arcCreationMode",
    c"axesFixed",
    c"axesFloating",
    c"axesOrigin",
    c"cameraBar",
    c"contextMenus",
    c"crosshairSize",
    c"crosshairs",
    c"defaultMetricTemplate",
    c"defaultTemplate",
    c"dialogLastPanel",
    c"dialogMemory",
    c"dialogPreview",
    c"dimSeparationSnaps",
    c"displayGrid",
    c"doorWindowLibrary",
    c"editDisplay",
    c"estimatingList",
    c"estimatingListSpec",
    c"estimatingMasterList",
    c"grid",
    c"gridSnaps",
    c"hotkeyPreset",
    c"hotkeys",
    c"ifc",
    c"interfaceTheme",
    c"layerColumns",
    c"layersSelectedOnly",
    c"layersTree",
    c"layersUsedOnly",
    c"layoutDrawingSheet",
    c"libraryBrowser",
    c"lighting",
    c"materials",
    c"menuShowIcons",
    c"monochrome",
    c"newPlanUnits",
    c"objectSnaps",
    c"paletteFamily",
    c"panelDisplay",
    c"panoSize",
    c"perpendicular",
    c"polygonRoom",
    c"recordPath",
    c"renderingBar",
    c"scrollDistance",
    c"showAbove",
    c"showBelow",
    c"showGrid",
    c"showLineWeights",
    c"showSidebar",
    c"showSnap",
    c"showStatusBar",
    c"showToolbars",
    c"sideWindows",
    c"stairs",
    c"startEndIndicators",
    c"statusFields",
    c"stopWhenConnected",
    c"templates",
    c"temporaryDimensions",
    c"toolPalette",
    c"toolbarArrangement",
    c"toolbarButtonSize",
    c"toolbarConfig",
    c"toolbarMode",
    c"toolbarsHidden",
    c"video",
    c"viewColors",
    c"wallFill",
    c"walls",
];

fn portable_key(name: &CStr) -> bool {
    PORTABLE_KEYS.contains(&name)
}

fn profile_preferences(data: PlanRef<'_>) -> json::Owned {
    let earlier = data.field(c"prefs");
    let mut values = json::Owned::empty_object();
    let mut edit = values.edit();
    for item in earlier.children() {
        if let Some(key) = item.key().filter(|key| portable_key(key)) {
            if item.kind() != NIL {
                edit.copy_value(key, item);
            }
        }
    }
    if !edit.view().has(c"newPlanUnits") && !earlier.text(c"units").is_empty() {
        let metric = [c"mm", c"cm", c"m"]
            .iter()
            .any(|unit| earlier.is(c"units", unit));
        edit.set_text(
            c"newPlanUnits",
            if metric { c"metric" } else { c"imperial" },
        );
    }
    // Older profiles prefixed these two display options with the UI name.
    for (suffix, current) in [
        (c"ShowToolbars", c"showToolbars"),
        (c"ShowStatusBar", c"showStatusBar"),
    ] {
        if edit.view().has(current) {
            continue;
        }
        if let Some(old) = earlier
            .children()
            .filter_map(|item| item.key())
            .find(|key| key.to_bytes().ends_with(suffix.to_bytes()))
        {
            edit.set_flag(current, earlier.option(old, true));
        }
    }
    edit.copy_value(c"lastChildTools", data.field(c"toolbar-last-used"));
    values
}

fn preference_changes(
    mut dest: PlanEdit<'_>,
    incoming: PlanRef<'_>,
    replace: bool,
    library: PlanRef<'_>,
    profile: PlanRef<'_>,
) -> i32 {
    let mut changes = 0;
    for item in incoming.children() {
        let Some(name) = item.key() else {
            continue;
        };
        let old = dest.view().field(name);
        if !old.is_null() && (!replace || old.stamp(0) == item.stamp(0)) {
            continue;
        }
        if name == c"defaultTemplate" || name == c"defaultMetricTemplate" {
            let plan = template_by_id(library, profile, item.as_text()).field(c"plan");
            if plan.is_null() || uses_metric(plan) != (name == c"defaultMetricTemplate") {
                continue;
            }
        }
        dest.copy_value(name, item);
        changes += 1;
    }
    changes
}

/// # Safety
/// Plan migration requires the editor thread with its catalog and preferences loaded.
unsafe fn add_template(
    items: &mut PlanEdit<'_>,
    source: PlanRef<'_>,
    library: PlanRef<'_>,
) -> bool {
    let (ident, name) = (source.id(), source.text(c"name"));
    let plan = source.field(c"plan");
    if plan.kind() != OBJECT
        || ident.is_empty()
        || ident.count_bytes() > 240
        || name.is_empty()
        || name.count_bytes() > 1023
        || items.view().kind() != ARRAY
        || items.view().count() >= 32
        || !library.field(c"templates").find_id(ident).is_null()
        || !items.view().find_id(ident).is_null()
        || items.view().children().any(|t| {
            t.text(c"name")
                .to_bytes()
                .eq_ignore_ascii_case(name.to_bytes())
        })
    {
        return false;
    }
    let Some(mut candidate) = plan.duplicate() else {
        return false;
    };
    let units = source.text(c"units");
    if units == c"metric" || units == c"imperial" {
        candidate.edit().set_text(c"units", units);
    }
    // SAFETY: validation consumes a private copy, including on failed migration.
    let Some(doc) = (unsafe { PreviewDocument::load(candidate) }) else {
        return false;
    };
    let mut entry = json::Owned::empty_object();
    let mut row = entry.edit();
    row.set_text(c"id", ident);
    row.set_text(c"name", name);
    row.set_text(c"units", template_units(doc.drawing()));
    row.set_text(c"description", source.text(c"description"));
    row.set_text(c"created", source.text(c"created"));
    row.copy_value(c"plan", doc.drawing());
    items.append_owned(entry)
}

fn add_defaults(mut library: PlanEdit<'_>, defaults: PlanRef<'_>) -> i32 {
    let mut added = 0;
    for (metric, units) in [(false, c"imperial"), (true, c"metric")] {
        let mut source = defaults.field(units);
        if source.is_null() && defaults.has(c"settings") && uses_metric(defaults) == metric {
            source = defaults;
        }
        if source.settings().kind() != OBJECT || library.view().has(units) {
            continue;
        }
        let mut entry = json::Owned::empty_object();
        let mut row = entry.edit();
        row.copy_field(source, c"settings");
        row.set_text(c"units", units);
        row.set_text(c"saved", source.text(c"saved"));
        let walls = source.field(c"wallTypes");
        if walls.kind() == ARRAY && walls.count() <= MAX_WALL_TYPES {
            row.copy_value(c"wallTypes", walls);
        }
        library.replace(units, entry);
        added += 1;
    }
    added
}

fn add_material(mut catalog: PlanEdit<'_>, item: PlanRef<'_>) -> bool {
    let material = item.field(c"material");
    let custom = catalog.view().field(c"customMaterials");
    let ident = material.id().to_bytes();
    if !ident.starts_with(b"user:")
        || ident.len() == 5
        || ident.len() > 240
        || custom.count() >= 2048
        || !custom.find_id(material.id()).is_null()
    {
        return false;
    }
    let Some(mut draft) = material.duplicate() else {
        return false;
    };
    if let Some(asset) = material.text(c"texture").to_bytes().strip_prefix(b"asset:") {
        let image = item.field(c"image");
        let picture = image.id().to_bytes();
        if picture.is_empty()
            || picture.len() > 240
            || picture != asset
            || decode_asset(image, 32).is_none()
        {
            return false;
        }
        let Some(added) = import_picture_data(catalog.reborrow(), image, true) else {
            return false;
        };
        let reference = bounded_label(&[c"asset:", added.id()], 255);
        draft.edit().set_text(c"texture", &reference);
    }
    !store_finish(catalog, draft).is_null()
}

struct ImportData {
    settings: json::Owned,
    templates: json::Owned,
    catalog: json::Owned,
    plans: i32,
    defaults: i32,
    finishes: i32,
    skipped: i32,
    original: ImportRevision,
}

/// A review owns its drafts. No reference into the live profile survives
/// the dialog. Compare only the preferences that might be replaced since
/// the window manager can record unrelated dialog positions during review.
struct ImportRevision {
    templates: ProfileRevision,
    catalog: ProfileRevision,
    preferences: ProfileRevision,
}

impl ImportRevision {
    /// # Safety
    /// All three session roots must be live on the editor thread.
    unsafe fn current(&self, settings: PlanRef<'_>, options: PlanRef<'_>) -> bool {
        if !on_editor_thread() || preferences_active() {
            return false;
        }
        // SAFETY: read only current roots and compare old addresses by identity.
        unsafe {
            (!options.flag(c"library") || self.templates.current())
                && (!options.flag(c"materials") || self.catalog.current())
                && (!options.flag(c"preferences") || self.preferences.current_fields(settings))
        }
    }
}

/// # Safety
/// The editor thread owns the live profile, library and migration services.
unsafe fn prepare_import(data: PlanRef<'_>) -> ImportData {
    let settings = profile_preferences(data);
    // SAFETY: all session borrows end before the review can dispatch messages.
    let (templates, catalog, prefs, library) = unsafe {
        (
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(app().catalog.get()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let original = ImportRevision {
        templates: ProfileRevision::capture(ProfileFile::Templates, templates),
        catalog: ProfileRevision::capture(ProfileFile::Materials, catalog),
        preferences: ProfileRevision::capture_fields(ProfileFile::Settings, prefs, settings.view()),
    };
    let mut result = ImportData {
        settings,
        original,
        templates: templates
            .duplicate()
            .unwrap_or_else(json::Owned::empty_object),
        catalog: catalog
            .duplicate()
            .unwrap_or_else(json::Owned::empty_object),
        plans: 0,
        defaults: 0,
        finishes: 0,
        skipped: 0,
    };
    let mut profile = result.templates.edit();
    let mut items = profile.ensure_array(c"items");
    for t in data
        .field(c"idb:templates")
        .children()
        .chain(data.field(c"templates").children())
    {
        // SAFETY: migration reads the initialized session and a detached candidate.
        if unsafe { add_template(&mut items, t, library) } {
            result.plans += 1;
        } else {
            result.skipped += 1;
        }
    }
    result.defaults = add_defaults(profile, data.field(c"my-defaults"));
    for (i, item) in data.field(c"user-materials").children().enumerate() {
        if i < 2048 && add_material(result.catalog.edit(), item) {
            result.finishes += 1;
        } else {
            result.skipped += 1;
        }
    }
    result
}

impl ProfileFile {
    /// # Safety
    /// The editor has exclusive ownership of the corresponding live root.
    /// No reference into that root may survive its replacement.
    unsafe fn install_import(self, next: json::Owned) -> bool {
        // Unlike a session-only preference change an import must persist.
        if !on_editor_thread()
            || preferences_active()
            || self.path()[0] == 0
            || !self.save(next.view())
        {
            return false;
        }
        let previous = match self {
            Self::Settings => app().prefs.replace(next.into_raw()),
            Self::Templates => app().templates.replace(next.into_raw()),
            Self::Materials => app().catalog.replace(next.into_raw()),
        };
        // SAFETY: the session surrendered the old root after a successful save.
        unsafe { drop(previous) };
        true
    }
}

#[derive(Default)]
struct ImportResult {
    plans: i32,
    defaults: i32,
    materials: i32,
    preferences: i32,
    failed_templates: bool,
    failed_catalog: bool,
    failed_prefs: bool,
}

impl ImportResult {
    fn changed(&self) -> bool {
        self.plans != 0 || self.defaults != 0 || self.materials != 0 || self.preferences != 0
    }
    fn failed(&self) -> bool {
        self.failed_templates || self.failed_catalog || self.failed_prefs
    }

    fn message(&self) -> String {
        let mut summary=format!("Templates added    {}\nDefault sets added    {}\nMaterials added    {}\nPreferences updated    {}",self.plans,self.defaults,self.materials,self.preferences);
        if self.failed() {
            summary.push_str(
                "\n\nCheck the file location and size limit for each list that could not be saved.",
            );
        }
        if self.failed_templates {
            summary.push_str("\nTemplates and defaults were left unchanged (32 MB limit).");
        }
        if self.failed_catalog {
            summary.push_str("\nThe material catalog was left unchanged (16 MB limit).");
        }
        if self.failed_prefs {
            summary.push_str("\nPreferences were left unchanged (1 MB limit).");
        }
        summary
    }
}

impl ImportData {
    fn any(&self) -> bool {
        self.settings.view().count() != 0
            || self.plans != 0
            || self.defaults != 0
            || self.finishes != 0
    }

    /// # Safety
    /// The editor owns the session roots exclusively. No messages may be
    /// pumped between validating the revisions and installing all drafts.
    unsafe fn save(self, options: PlanRef<'_>) -> Option<ImportResult> {
        if !unsafe { self.original.current(self.settings.view(), options) } {
            return None;
        }
        let mut result = ImportResult::default();
        if options.flag(c"library") && (self.plans != 0 || self.defaults != 0) {
            if unsafe { ProfileFile::Templates.install_import(self.templates) } {
                result.plans = self.plans;
                result.defaults = self.defaults;
            } else {
                result.failed_templates = true;
            }
        }
        if options.flag(c"materials") && self.finishes != 0 {
            if unsafe { ProfileFile::Materials.install_import(self.catalog) } {
                result.materials = self.finishes;
            } else {
                result.failed_catalog = true;
            }
        }
        if options.flag(c"preferences") {
            // Read the latest preferences and only templates actually installed.
            // Unchecked or failed template imports cannot become the default.
            let mut next = unsafe { PlanRef::from_raw(app().prefs.get()) }
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object);
            let changes = preference_changes(
                next.edit(),
                self.settings.view(),
                options.flag(c"replace"),
                unsafe { PlanRef::from_raw(scene_library().data) },
                unsafe { PlanRef::from_raw(app().templates.get()) },
            );
            if changes != 0 {
                if unsafe { ProfileFile::Settings.install_import(next) } {
                    result.preferences = changes;
                } else {
                    result.failed_prefs = true;
                }
            }
        }
        Some(result)
    }

    fn fields(&self, name: &CStr, partial: bool) -> (InspectorFields, json::Owned) {
        let prefs = self.settings.view().count();
        let library = self.plans != 0 || self.defaults != 0;
        let materials = self.finishes != 0;
        let mut options = json::Owned::empty_object();
        options.edit().set_flag(c"preferences", prefs != 0);
        options.edit().set_flag(c"library", library);
        options.edit().set_flag(c"materials", materials);
        let summary = CString::new(format!(
            "Templates {}   Defaults {}   Materials {}   Preferences {}",
            self.plans, self.defaults, self.finishes, prefs
        ))
        .expect("integer counts");
        let skipped = CString::new(format!(
            "Duplicates or unsupported items skipped    {}",
            self.skipped
        ))
        .expect("integer count");
        let mut fields = InspectorFields::default();
        let page = wide_str!("Import");
        fields
            .add(page, c"_profile", wide_str!("Earlier profile"), READ_FIELD)
            .options(name);
        fields
            .add(page, c"_count", wide_str!("Available"), READ_FIELD)
            .options(&summary);
        for (key, label, available, empty) in [
            (
                c"library",
                wide_str!("Add templates and defaults").as_slice(),
                library,
                c"None to add",
            ),
            (
                c"materials",
                wide_str!("Add user materials"),
                materials,
                c"None to add",
            ),
            (
                c"preferences",
                wide_str!("Import preferences"),
                prefs != 0,
                c"None to add",
            ),
            (
                c"replace",
                wide_str!("Replace existing preferences"),
                prefs != 0,
                c"No",
            ),
        ] {
            fields
                .add(
                    page,
                    key,
                    label,
                    if available { CHECK_BOX } else { READ_FIELD },
                )
                .options(empty);
        }
        fields
            .add(page, c"_info", wide_str!("Review"), READ_FIELD)
            .options(&skipped);
        if partial {
            fields
                .add(page, c"_warning", wide_str!("Partial import"), READ_FIELD)
                .options(c"Some data could not be read. Close the old editor before retrying.");
        }
        (fields, options)
    }

    /// # Safety
    /// Run on the editor thread with a live main window and session roots.
    unsafe fn review(self, name: &CStr, partial: bool) {
        let (mut fields, mut options) = self.fields(name, partial);
        let ui=Inspector{
            owner:app().main.get(),
            help:wide_ptr!("Bring data from an earlier profile into HomeCraft. Import adds missing entries. Replace existing preferences lets earlier values take precedence. File history, recovery and undo settings stay unchanged. The earlier profile is read only."),
            ..Default::default()
        };
        // SAFETY: only the private options tree is lent to the inspector.
        if !unsafe { fields.edit_using(wide_str!("Import Earlier Data"), &mut options, ui) }
            || !on_editor_thread()
            || preferences_active()
        {
            return;
        }
        let selected = options.view();
        if ![c"preferences", c"materials", c"library"]
            .into_iter()
            .any(|k| selected.flag(k))
        {
            return;
        }
        let Some(result) = (unsafe { self.save(selected) }) else {
            unsafe {
                notice(wide_ptr!(
                    "The profile changed during review. Please review the import again."
                ))
            };
            return;
        };
        if result.changed() {
            // SAFETY: replacements have finished and no session borrows
            // remain while the main window and browsers process messages.
            unsafe {
                migrate_templates();
                preferences_apply();
                theme_update();
                app().rebuild.set(true);
                preview_stop();
                arrange_windows();
                for i in 0..PANEL_COUNT {
                    browser_refresh(i, true);
                }
                view_refresh();
                update_ui();
                redraw();
            }
        }
        let mut summary: Vec<u16> = result.message().encode_utf16().chain([0]).collect();
        unsafe {
            native_prompt(
                app().main.get(),
                summary.as_mut_ptr(),
                wide_ptr!("Import Earlier Data"),
                if result.failed() { 48 } else { 64 },
            )
        };
    }
}

thread_local! {
    static IMPORTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// # Safety
/// Must run on the UI thread with the session initialized.
#[no_mangle]
pub unsafe extern "C" fn import_profile() {
    if !on_editor_thread() || preferences_active() || IMPORTING.get() {
        return;
    }
    // Keep recursive commands out until all import dialogs have returned.
    scoped_value(&IMPORTING, true, || unsafe { choose_profile() });
}

/// # Safety
/// Run once per import on the initialized editor thread.
unsafe fn choose_profile() {
    const PROFILES: [(&str, &CStr); 2] = [
        ("Open 3D House Designer", c"Open 3D House Designer"),
        ("Open Architect", c"Open Architect"),
    ];
    let folder = app().roaming.get();
    let roaming = wide_content(&folder);
    let found: Vec<_> = PROFILES
        .into_iter()
        .filter(|(name, _)| {
            profile_folder(roaming, &wide(name)).is_some_and(|profile| {
                profile_folder(&profile, &wide("Local Storage")).is_some()
                    || profile_folder(&profile, &wide("IndexedDB")).is_some()
            })
        })
        .collect();
    if found.is_empty() {
        unsafe {
            notice(wide_ptr!(
                "No earlier profile was found for this Windows account."
            ))
        };
        return;
    }
    let pick = if found.len() > 1 {
        let rows = found
            .iter()
            .enumerate()
            .map(|(i, (_, name))| ListChoice::new(name, c"", i as i32, true))
            .collect();
        let choices =
            ChoicePrompt::new(wide_str!("Earlier Profiles"), rows, 0, wide_str!("Review"));
        unsafe { choices.show(app().main.get()) }
    } else {
        0
    };
    let Some(&(name, label)) = usize::try_from(pick).ok().and_then(|i| found.get(i)) else {
        return;
    };
    // Recheck the source and the session after the modal choice.
    if !on_editor_thread() || preferences_active() || wide_content(&app().roaming.get()) != roaming
    {
        return;
    }
    let Some(profile) = profile_folder(roaming, &wide(name)) else {
        return;
    };
    let (data, partial) = {
        let _wait = WaitCursor::enter();
        let (raw, partial) = earlier_profile(&profile);
        (unsafe { prepare_import(raw.view()) }, partial)
    };
    if data.any() {
        unsafe { data.review(label, partial) };
    } else if partial {
        unsafe {
            notice(wide_ptr!(
                "The earlier profile could not be read. Close the old editor and try again."
            ))
        };
    } else {
        unsafe {
            notice(wide_ptr!(
                "No new templates, materials, defaults or preferences were found."
            ))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_are_checked_before_replacing_a_valid_entry() {
        let mut data = json::Owned::empty_object();
        assert!(store_json(data.edit(), c"prefs", br#"{"angleStep":42}"#));
        assert!(store_json(data.edit(), c"idb:templates", br#"[{}]"#));
        let before = data.view().stamp(0);
        for (name, text) in [
            (c"prefs", b"[]".as_slice()),
            (c"prefs", b"{"),
            (c"user-materials", b"{}"),
            (c"idb:templates", b"null"),
        ] {
            assert!(!store_json(data.edit(), name, text));
        }
        assert_eq!(data.view().stamp(0), before);
    }

    #[test]
    fn migrate_earlier_options_without_copying_private_settings() {
        let data=json::Owned::from_bytes(br#"{"prefs":{"units":"cm","legacyShowToolbars":false,"legacyShowStatusBar":false,"showStatusBar":true,"autosave":false,"undoEnabled":false,"showGrid":null,"recentFiles":["old"],"newPlanUnits":null},"toolbar-last-used":{"walls":"wallExterior"}}"#).unwrap();
        let prefs = profile_preferences(data.view());
        let p = prefs.view();
        assert!(p.is(c"newPlanUnits", c"metric"));
        assert!(!p.option(c"showToolbars", true));
        assert!(p.flag(c"showStatusBar"));
        assert!(p.field(c"lastChildTools").is(c"walls", c"wallExterior"));
        for key in [
            c"autosave",
            c"undoEnabled",
            c"recentFiles",
            c"showGrid",
            c"legacyShowToolbars",
        ] {
            assert!(!p.has(key));
        }
    }

    #[test]
    fn preference_defaults_require_installed_templates_of_matching_units() {
        let templates =
            json::Owned::from_bytes(br#"{"items":[{"id":"first","plan":{"units":"metric"}}]}"#)
                .unwrap();
        let mut prefs = json::Owned::from_bytes(br#"{"showGrid":true}"#).unwrap();
        let request = json::Owned::from_bytes(
            br#"{"showGrid":false,"defaultMetricTemplate":"first","defaultTemplate":"first"}"#,
        )
        .unwrap();
        let update = |p: &mut json::Owned, replace: bool, installed: PlanRef<'_>| {
            preference_changes(
                p.edit(),
                request.view(),
                replace,
                PlanRef::empty(),
                installed,
            )
        };
        assert_eq!(update(&mut prefs, false, PlanRef::empty()), 0);
        assert_eq!(update(&mut prefs, false, templates.view()), 1);
        assert!(prefs.view().is(c"defaultMetricTemplate", c"first"));
        assert!(!prefs.view().has(c"defaultTemplate"));
        assert_eq!(update(&mut prefs, true, templates.view()), 1);
        assert!(!prefs.view().flag(c"showGrid"));
        assert_eq!(update(&mut prefs, true, templates.view()), 0);
    }

    #[test]
    fn invalid_images_do_not_add_a_dangling_material() {
        let mut catalog = json::Owned::empty_object();
        for item in [br#"{"material":{"id":"user:m","texture":"asset:brick"}}"#.as_slice(),br#"{"material":{"id":"user:m","texture":"asset:brick"},"image":{"id":"brick","data":"bad"}}"#,br#"{"material":{"id":"user:"}}"#]{
            let source=json::Owned::from_bytes(item).unwrap();
            let original=source.view().stamp(0);
            assert!(!add_material(catalog.edit(),source.view()));
            assert_eq!(source.view().stamp(0),original);
            assert_eq!(catalog.view().count(),0);
        }
    }

    #[test]
    fn defaults_are_kept_separate_by_unit_and_do_not_overwrite_existing_data() {
        let mut local =
            json::Owned::from_bytes(br#"{"metric":{"settings":{"ceilingHeight":90}}}"#).unwrap();
        let source=json::Owned::from_bytes(br#"{"settings":{"ceilingHeight":120},"units":"imperial","wallTypes":{},"metric":{"settings":{"ceilingHeight":80}}}"#).unwrap();
        assert_eq!(add_defaults(local.edit(), source.view()), 1);
        assert_eq!(add_defaults(local.edit(), source.view()), 0);
        assert_eq!(
            local
                .view()
                .field(c"metric")
                .settings()
                .num(c"ceilingHeight"),
            90.
        );
        assert_eq!(
            local
                .view()
                .field(c"imperial")
                .settings()
                .num(c"ceilingHeight"),
            120.
        );
        assert!(!local.view().field(c"imperial").has(c"wallTypes"));
    }

    fn put_var(out: &mut Vec<u8>, mut n: u64) {
        while n >= 128 {
            out.push(n as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
    }

    fn put_span(out: &mut Vec<u8>, data: &[u8]) {
        put_var(out, data.len() as u64);
        out.extend_from_slice(data);
    }

    fn log_record(kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = masked_crc(Some(kind), payload).to_le_bytes().to_vec();
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.push(kind);
        out.extend_from_slice(payload);
        out
    }

    fn write_batch(seq: u64, writes: &[(&[u8], Option<&[u8]>)]) -> Vec<u8> {
        let mut out = seq.to_le_bytes().to_vec();
        out.extend_from_slice(&(writes.len() as u32).to_le_bytes());
        for (key, value) in writes {
            out.push(u8::from(value.is_some()));
            put_span(&mut out, key);
            if let Some(value) = value {
                put_span(&mut out, value);
            }
        }
        out
    }

    fn local_key(name: &str) -> Vec<u8> {
        [&b"_file://\0\x01house-designer:"[..], name.as_bytes()].concat()
    }

    fn be_wide(text: &str) -> Vec<u8> {
        text.bytes().flat_map(|b| [0, b]).collect()
    }

    // One table block with its type byte and checksum, uncompressed.
    fn table_block(entries: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (key, value) in entries {
            put_var(&mut out, 0);
            put_var(&mut out, key.len() as u64);
            put_var(&mut out, value.len() as u64);
            out.extend_from_slice(key);
            out.extend_from_slice(value);
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.push(0);
        let check = masked_crc(None, &out);
        out.extend_from_slice(&check.to_le_bytes());
        out
    }

    fn internal_key(key: &[u8], seq: u64, put: bool) -> Vec<u8> {
        [key, &((seq << 8) | u64::from(put)).to_le_bytes()[..]].concat()
    }

    #[test]
    fn integers_stop_at_the_end_of_the_record() {
        let mut s: &[u8] = &[0xac, 0x02, 7];
        assert_eq!(varint(&mut s), Some(300));
        assert_eq!(s, [7]);
        assert_eq!(varint(&mut &[0x80u8, 0x80][..]), None);
        let mut most = vec![0xff; 9];
        most.push(1);
        assert_eq!(varint(&mut &most[..]), Some(u64::MAX));
        *most.last_mut().unwrap() = 2;
        assert_eq!(varint(&mut &most[..]), None);
        assert_eq!(little(&[1, 2, 3]), 0x030201);
        let mut s: &[u8] = &[2, 9, 8, 7];
        assert_eq!(read_span(&mut s), Some(&[9u8, 8][..]));
        assert_eq!(take(&mut s, 2), None);
        assert_eq!(read_span(&mut &[3u8, 1, 2][..]), None);
    }

    #[test]
    fn checksums_match_the_published_vector() {
        let expected = 0xe3069283u32.rotate_right(15).wrapping_add(0xa282ead8);
        assert_eq!(masked_crc(None, b"123456789"), expected);
        assert_eq!(masked_crc(Some(b'1'), b"23456789"), expected);
    }

    #[test]
    fn expansion_copies_overlaps_and_stays_in_budget() {
        let mut r = Reader::new(false);
        // Three literal bytes, then nine copied from three bytes back.
        let packed = [12, 8, b'a', b'b', b'c', 0x15, 3];
        assert_eq!(r.uncompress(&packed).as_deref(), Some(&b"abcabcabcabc"[..]));
        assert_eq!(r.expanded, 12);
        for bad in [
            &[12, 8, b'a', b'b', b'c', 0x15, 0][..],
            &[12, 8, b'a', b'b', b'c', 0x15, 4],
            &[4, 8, b'a', b'b', b'c', 0x15, 3],
            &[3, 8, b'a', b'b', b'c', 0],
            &[3, 8, b'a', b'b'],
            &[0],
        ] {
            assert_eq!(r.uncompress(bad), None, "{bad:?}");
        }
        r.expanded = MAX_SCAN - 2;
        assert_eq!(r.uncompress(&[3, 8, b'a', b'b', b'c']), None);
    }

    #[test]
    fn only_editor_keys_are_kept() {
        assert_eq!(local_slot(&local_key("prefs")), Some(Slot::Local(0)));
        assert_eq!(local_slot(&local_key("templates")), Some(Slot::Local(4)));
        assert_eq!(local_slot(&local_key("other")), None);
        assert_eq!(local_slot(&local_key("")), None);
        assert_eq!(local_slot(b"_https://x\0\x01house-designer:prefs"), None);
        let mut wide_name = b"_file://\0\0".to_vec();
        wide_name.extend("house-designer:my-defaults".bytes().flat_map(|b| [b, 0]));
        assert_eq!(local_slot(&wide_name), Some(Slot::Local(2)));
        wide_name.pop();
        assert_eq!(local_slot(&wide_name), None);
    }

    #[test]
    fn template_keys_need_the_named_database_and_store() {
        let mut r = Reader::new(true);
        let mut mapping = vec![0, 0, 0, 0, 201, 9];
        mapping.extend(be_wide("file__0@1"));
        mapping.push(14);
        mapping.extend(be_wide("house-designer"));
        assert_eq!(r.template_slot(&mapping), Some(Slot::DatabaseId));
        *mapping.last_mut().unwrap() = b'x';
        assert_eq!(r.template_slot(&mapping), None);
        assert_eq!(r.template_slot(&[0, 5, 0, 0, 1]), Some(Slot::Name(0)));
        assert_eq!(
            r.template_slot(&[0, 5, 0, 0, 50, 1, 0]),
            Some(Slot::Store(0))
        );
        for (index, slot) in [(1, Slot::Templates(1)), (3, Slot::Blob(1))] {
            let mut key = vec![0, 6, 1, index, 1, 9];
            key.extend(be_wide("templates"));
            assert_eq!(r.template_slot(&key), Some(slot));
            key[2] = 2;
            assert_eq!(r.template_slot(&key), None);
        }
        assert_eq!(r.template_slot(&[0, 5, 0, 0]), None);
        assert_eq!(r.template_slot(&[]), None);
        for db in 7..7 + MAX_DATABASES as u8 {
            r.template_slot(&[0, db, 0, 0, 1]);
        }
        assert_eq!(r.db.len(), MAX_DATABASES);
        assert_eq!(r.template_slot(&[0, 99, 0, 0, 1]), None);
    }

    #[test]
    fn version_edits_track_live_tables() {
        let mut r = Reader::new(false);
        let mut edit = vec![2, 7, 9, 4];
        for number in [5, 6] {
            edit.extend([7, 0, number, 10, 1, b'a', 1, b'b']);
        }
        edit.extend([6, 0, 5]);
        assert_eq!(r.version_edit(&edit), Some(()));
        assert_eq!((r.log, r.previous), (7, 4));
        assert_eq!(r.tables, [6]);
        assert_eq!(r.version_edit(&[7, 0, 0, 10, 1, b'a', 1, b'b']), None);
        assert_eq!(r.version_edit(&[8, 1]), None);
        assert_eq!(r.version_edit(&[7, 0, 9, 10, 1, b'a']), None);
    }

    #[test]
    fn newest_write_wins_and_deletions_clear() {
        let mut r = Reader::new(false);
        let key = local_key("prefs");
        let batch = write_batch(5, &[(&key, Some(b"\x01{}")), (b"skipped", Some(b"x"))]);
        let (mut parts, mut pending) = (Vec::new(), false);
        assert!(r.log_block(
            &log_record(1, &batch),
            true,
            false,
            &mut parts,
            &mut pending
        ));
        assert_eq!(r.local[0].data, b"\x01{}");
        assert_eq!((r.local[0].sequence, r.retained), (5, 3));
        // An older write is ignored.
        let older = write_batch(4, &[(&key, Some(b"\x01[1]"))]);
        assert!(r.log_block(
            &log_record(1, &older),
            true,
            false,
            &mut parts,
            &mut pending
        ));
        assert_eq!(r.local[0].data, b"\x01{}");
        // A record split across two pieces, deleting the value.
        let delete = write_batch(9, &[(&key, None)]);
        let (first, rest) = delete.split_at(10);
        let block = [log_record(2, first), log_record(4, rest)].concat();
        assert!(r.log_block(&block, true, false, &mut parts, &mut pending));
        assert!(!pending && parts.is_empty());
        assert!(r.local[0].data.is_empty());
        assert_eq!((r.local[0].sequence, r.retained), (9, 0));
    }

    #[test]
    fn damaged_logs_are_rejected() {
        let key = local_key("prefs");
        let batch = write_batch(1, &[(&key, Some(b"\x01{}"))]);
        let attempt = |block: &[u8]| {
            let (mut parts, mut pending) = (Vec::new(), false);
            Reader::new(false).log_block(block, true, false, &mut parts, &mut pending) && !pending
        };
        let good = log_record(1, &batch);
        assert!(attempt(&good));
        let mut flipped = good.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert!(!attempt(&flipped));
        assert!(!attempt(&good[..good.len() - 1]));
        assert!(!attempt(&log_record(4, &batch)));
        assert!(!attempt(&log_record(2, &batch)));
        assert!(!attempt(&[good.as_slice(), &[0, 0, 0][..]].concat()));
        assert!(attempt(&[good.as_slice(), &[0; 7][..]].concat()));
        // The count promises a second write which is absent.
        let mut short = batch.clone();
        short[8] = 2;
        assert!(!attempt(&log_record(1, &short)));
    }

    #[test]
    fn stored_text_must_be_one_string() {
        let value = [255, 15, b'"', 2, b'[', b']'];
        assert_eq!(clone_string(&value), Some((&b"[]"[..], b'"')));
        assert_eq!(
            clone_string(&[255, 15, b'"', 2, b'[', b']', 0]).map(|v| v.1),
            Some(b'"')
        );
        assert_eq!(clone_string(&[255, 15, b'"', 2, b'[', b']', 0, 0]), None);
        assert_eq!(clone_string(&[255, 15, b'o', 2, b'[', b']']), None);
        assert_eq!(clone_string(&[255, 15, b'"', 3, b'[', b']']), None);
        assert_eq!(clone_string(&[15, b'"', 2, b'[', b']']), None);
        let mut wrapped = vec![255, 17, 254];
        wrapped.extend([0; 12]);
        wrapped.extend([255, 15, 0, 0, b'c', 2, b'[', 0]);
        assert_eq!(clone_string(&wrapped), Some((&[b'[', 0][..], b'c')));
        wrapped[5] = 1;
        assert_eq!(clone_string(&wrapped), None);
    }

    #[test]
    fn text_becomes_utf8_or_is_refused() {
        assert_eq!(
            decode_text(b"[\xe9]", 1).as_deref(),
            Some("[\u{e9}]".as_bytes())
        );
        assert_eq!(
            decode_text(b"[\xe9]", b'"').as_deref(),
            Some("[\u{e9}]".as_bytes())
        );
        assert_eq!(
            decode_text(b"[\xe9]", b'S').as_deref(),
            Some(&b"[\xe9]"[..])
        );
        let pair = [0x3d, 0xd8, 0xe0, 0xdf];
        assert_eq!(
            decode_text(&pair, 0).as_deref(),
            Some("\u{1f7e0}".as_bytes())
        );
        assert_eq!(
            decode_text(&pair, b'c').as_deref(),
            Some("\u{1f7e0}".as_bytes())
        );
        assert_eq!(decode_text(&pair[..2], 0), None);
        assert_eq!(decode_text(&pair[..3], 0), None);
        assert_eq!(decode_text(b"", 1), None);
    }

    #[test]
    fn paths_stay_within_the_supported_length() {
        assert_eq!(
            path_part(&wide("C:\\a"), &wide("b")),
            Some(wide("C:\\a\\b"))
        );
        assert_eq!(path_part(&[], &wide("b")), None);
        assert_eq!(path_part(&wide("a"), &[]), None);
        assert!(path_part(&vec![97; PATH_UNITS - 3], &wide("b")).is_some());
        assert!(path_part(&vec![97; PATH_UNITS - 2], &wide("b")).is_none());
    }

    #[test]
    fn a_profile_on_disk_is_read_from_tables_and_logs() {
        let root = std::env::temp_dir().join(format!("oa-legacy-test-{}", std::process::id()));
        let dir = root.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&dir).unwrap();
        let source: Vec<u16> = root.as_os_str().encode_wide().collect();
        assert_eq!(read_store(&source, true), (Vec::new(), true));
        // Empty store folder: CURRENT is required.
        assert_eq!(read_store(&source, false), (Vec::new(), false));

        let prefs = local_key("prefs");
        let defaults = local_key("my-defaults");
        let data = table_block(&[
            (internal_key(&defaults, 1, true), b"\x01{\"d\":1}".to_vec()),
            (internal_key(&prefs, 2, true), b"\x01{\"old\":1}".to_vec()),
        ]);
        let mut data_handle = Vec::new();
        put_var(&mut data_handle, 0);
        put_var(&mut data_handle, data.len() as u64 - 5);
        let index = table_block(&[(internal_key(b"~", 0, true), data_handle.clone())]);
        let mut footer = data_handle.clone();
        put_var(&mut footer, data.len() as u64);
        put_var(&mut footer, index.len() as u64 - 5);
        footer.resize(40, 0);
        footer.extend_from_slice(&TABLE_MAGIC.to_le_bytes());
        std::fs::write(dir.join("000004.ldb"), [data, index, footer].concat()).unwrap();

        let edit = [2, 3, 7, 0, 4, 10, 1, b'a', 1, b'b'];
        std::fs::write(dir.join("MANIFEST-000001"), log_record(1, &edit)).unwrap();
        std::fs::write(dir.join("CURRENT"), "MANIFEST-000001\n").unwrap();
        let recent = write_batch(3, &[(&prefs, Some(b"\x01{\"new\":1}"))]);
        std::fs::write(dir.join("000003.log"), log_record(1, &recent)).unwrap();
        // Older than the live log, so it must be ignored.
        let stale = write_batch(9, &[(&prefs, Some(b"\x01{\"stale\":1}"))]);
        std::fs::write(dir.join("000002.log"), log_record(1, &stale)).unwrap();

        let (found, complete) = read_store(&source, false);
        assert!(complete);
        assert_eq!(
            found,
            [
                (c"prefs", b"{\"new\":1}".to_vec()),
                (c"my-defaults", b"{\"d\":1}".to_vec()),
            ]
        );

        // A table named by the manifest but damaged makes the store partial.
        let table = dir.join("000004.ldb");
        let mut bytes = std::fs::read(&table).unwrap();
        bytes[3] ^= 1;
        std::fs::write(&table, bytes).unwrap();
        assert_eq!(read_store(&source, false), (Vec::new(), false));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_portable_preferences_transfer() {
        assert!(portable_key(c"hotkeys"));
        assert!(portable_key(c"walls"));
        assert!(!portable_key(c"recentFiles"));
        assert!(!portable_key(c""));
        assert!(PORTABLE_KEYS.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
