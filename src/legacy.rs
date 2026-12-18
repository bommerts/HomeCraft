use crate::*;
const PROFILE_MB: i32 = 1048576;
const MAX_RECORD: i32 = 35651584;
const MAX_SCAN: i32 = 268435456;
const MAX_FILES: i32 = 2048;
const LOG_BLOCK: i32 = 32768;
const KEY_LIMIT: i32 = 1024;
#[repr(C)]
#[derive(Copy, Clone)]
struct Span {
    pub p: *mut u8,
    pub n: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Value {
    pub sequence: u64,
    pub p: *mut u8,
    pub n: usize,
}
static mut local_keys: [*mut i8; 6] = unsafe {
    [
        c"prefs".as_ptr().cast_mut(),
        c"user-materials".as_ptr().cast_mut(),
        c"my-defaults".as_ptr().cast_mut(),
        c"idb:templates".as_ptr().cast_mut(),
        c"templates".as_ptr().cast_mut(),
        c"toolbar-last-used".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct TemplateDB {
    pub number: u64,
    pub name: Value,
    pub store: Value,
    pub templates: Value,
    pub blob: Value,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Reader {
    pub crc: [u32; 256],
    pub io: usize,
    pub expanded: usize,
    pub retained: usize,
    pub entries: u32,
    pub indexed: bool,
    pub local: [Value; 6],
    pub database_id: Value,
    pub db: [TemplateDB; 16],
    pub databases: i32,
    pub log: u64,
    pub previous: u64,
    pub tables: [u64; 2048],
    pub count: i32,
}
unsafe fn little(p: *mut u8, n: i32) -> u64 {
    let mut value: u64 = 0u64;
    {
        let mut i: i32 = n;
        while i > 0 {
            value = ((value << 8) | (*p.offset((i - 1) as isize) as u64));
            i -= 1;
        }
    }
    return value;
}

unsafe fn take(s: *mut Span, n: usize, out: *mut Span) -> bool {
    if n > (*s).n {
        return false;
    }
    if !out.is_null() {
        (*out) = Span { p: (*s).p, n: n };
    }
    if n != 0 {
        {
            let place = &raw mut (*s).p;
            *place = (*place).offset(n as isize);
            *place
        };
    }
    (*s).n -= n;
    return true;
}

unsafe fn varint(s: *mut Span, out: *mut u64) -> bool {
    let mut n: u64 = 0u64;
    {
        let mut shift: i32 = 0;
        while shift <= 63 && (*s).n != 0 {
            {
                let b: u32 = *{
                    let place = &raw mut (*s).p;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                } as u32;
                (*s).n -= 1;
                if shift == 63 && b > 1u32 {
                    return false;
                }
                n |= (((b & 127u32) as u64) << shift);
                if (b & 128u32) == 0 {
                    (*out) = n;
                    return true;
                }
            }
            shift += 7;
        }
    }
    return false;
}

unsafe fn read_span(s: *mut Span, part: *mut Span) -> bool {
    let mut n: u64 = 0;
    return ((varint(s, &raw mut n) as i32) != 0
        && n <= ((*s).n as u64)
        && (take(s, n as usize, part) as i32) != 0);
}

unsafe fn same_key(s: Span, name: *mut i8, wide_be: bool) -> bool {
    let n: usize = strlen(name);
    if !wide_be {
        return s.n == n && memcmp(s.p as *mut c_void, name as *mut c_void, n) == 0;
    }
    if s.n != n * 2usize {
        return false;
    }
    {
        let mut i: usize = 0usize;
        while i < n {
            if (*s.p.offset((2usize * i) as isize) as i32) != 0
                || (*s.p.offset((2usize * i + 1usize) as isize) as i32)
                    != ((*name.offset(i as isize) as u8) as i32)
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn discard_value(v0: *mut Value) {
    free((*v0).p as *mut c_void);
    (*v0) = zeroed::<Value>();
}

unsafe fn keep_value(r: *mut Reader, v0: *mut Value, seq: u64, value: Span) -> bool {
    if seq <= (*v0).sequence {
        return true;
    }
    (*r).retained -= (*v0).n;
    discard_value(v0);
    if value.n > (MAX_RECORD as usize) || value.n + (*r).retained > ((64 * PROFILE_MB) as usize) {
        return false;
    }
    (*v0).sequence = seq;
    (*v0).n = value.n;
    if value.n != 0 {
        (*v0).p = malloc(value.n) as *mut u8;
        if (*v0).p.is_null() {
            return false;
        }
        memcpy((*v0).p as *mut c_void, value.p as *mut c_void, value.n);
        (*r).retained += value.n;
    }
    return true;
}

// Chromium stores the database, object store and index IDs in the key prefix.
// Require the named database and store before decoding a template string.

unsafe fn template_slot(r: *mut Reader, mut k: Span) -> *mut Value {
    if k.n == 0 {
        return null_mut::<Value>();
    }
    let sizes: u32 = *k.p as u32;
    let a: i32 = (1u32 + (sizes >> 5)) as i32;
    let b: i32 = (1u32 + ((sizes >> 2) & 7u32)) as i32;
    let c: i32 = (1u32 + (sizes & 3u32)) as i32;
    if (k.n <= ((1 + a + b + c) as usize)) {
        return null_mut::<Value>();
    }
    let db: u64 = little(k.p.offset(1isize), a);
    let store: u64 = little(k.p.offset(1isize).offset(a as isize), b);
    let index: u64 = little(k.p.offset(1isize).offset(a as isize).offset(b as isize), c);
    if db > (9223372036854775807i64 as u64) {
        return null_mut::<Value>();
    }
    take(&raw mut k, (1 + a + b + c) as usize, null_mut::<Span>());
    if db == 0 {
        let mut units: u64 = 0;
        let mut origin: Span = zeroed::<Span>();
        if (store != 0
            || index != 0
            || (*k.p as i32) != 201
            || !take(&raw mut k, 1usize, null_mut::<Span>())
            || !varint(&raw mut k, &raw mut units)
            || units != 9u64
            || !take(&raw mut k, 18usize, &raw mut origin)
            || !same_key(origin, c"file__0@1".as_ptr().cast_mut(), true)
            || !varint(&raw mut k, &raw mut units)
            || units != 14u64
            || !same_key(k, c"house-designer".as_ptr().cast_mut(), true))
        {
            return null_mut::<Value>();
        }
        return &raw mut (*r).database_id;
    }
    let name: bool = store == 0 && index == 0 && k.n == 1usize && (*k.p.offset(0isize) as i32) == 1;
    let kv: bool = store == 0
        && index == 0
        && k.n == 3usize
        && (*k.p.offset(0isize) as i32) == 50
        && (*k.p.offset(1isize) as i32) == 1
        && (*k.p.offset(2isize)) == 0;
    if !name && !kv {
        if store != 1u64
            || (index != 1u64 && index != 3u64)
            || k.n != 20usize
            || (*k.p.offset(0isize) as i32) != 1
            || (*k.p.offset(1isize) as i32) != 9
        {
            return null_mut::<Value>();
        }
        take(&raw mut k, 2usize, null_mut::<Span>());
        if !same_key(k, c"templates".as_ptr().cast_mut(), true) {
            return null_mut::<Value>();
        }
    }
    let mut i: i32 = 0;
    while (i < (*r).databases
        && (*(&raw mut (*r).db as *mut TemplateDB).offset(i as isize)).number != db)
    {
        i += 1;
    }
    if (i == ((size_of::<[TemplateDB; 16]>() / size_of::<TemplateDB>()) as i32)) {
        return null_mut::<Value>();
    }
    let d: *mut TemplateDB = (&raw mut (*r).db as *mut TemplateDB).offset(i as isize);
    if i == (*r).databases {
        (*d).number = db;
        (*r).databases += 1;
    }
    return if (name as i32) != 0 {
        (&raw mut (*d).name)
    } else {
        (if (kv as i32) != 0 {
            (&raw mut (*d).store)
        } else {
            (if index == 1u64 {
                (&raw mut (*d).templates)
            } else {
                (&raw mut (*d).blob)
            })
        })
    };
}

unsafe fn local_slot(r: *mut Reader, mut k: Span) -> *mut Value {
    static mut origin: [i8; 9] = unsafe { [95i8, 102, 105, 108, 101, 58, 47, 47, 0] };
    static mut prefix: [i8; 16] = unsafe {
        [
            104i8, 111, 117, 115, 101, 45, 100, 101, 115, 105, 103, 110, 101, 114, 58, 0,
        ]
    };
    if (k.n <= size_of::<[i8; 9]>()
        || memcmp(
            k.p as *mut c_void,
            (&raw mut origin as *mut i8) as *mut c_void,
            size_of::<[i8; 9]>(),
        ) != 0)
    {
        return null_mut::<Value>();
    }
    take(&raw mut k, size_of::<[i8; 9]>(), null_mut::<Span>());
    let encoding: i32 = *k.p as i32;
    take(&raw mut k, 1usize, null_mut::<Span>());
    let mut ascii: [u8; 128] = [0; 128];
    if encoding == 0 {
        if (k.n % 2usize) != 0 || k.n / 2usize > size_of::<[u8; 128]>() {
            return null_mut::<Value>();
        }
        {
            let mut i: usize = 0usize;
            while i < k.n / 2usize {
                {
                    if (*k.p.offset((2usize * i + 1usize) as isize)) != 0 {
                        return null_mut::<Value>();
                    }
                    (*(&raw mut ascii as *mut u8).offset(i as isize)) =
                        *k.p.offset((2usize * i) as isize);
                }
                i += 1;
            }
        }
        k = Span {
            p: &raw mut ascii as *mut u8,
            n: k.n / 2usize,
        };
    } else if encoding != 1 {
        return null_mut::<Value>();
    }
    if (k.n < size_of::<[i8; 16]>()
        || memcmp(
            k.p as *mut c_void,
            (&raw mut prefix as *mut i8) as *mut c_void,
            size_of::<[i8; 16]>() - 1usize,
        ) != 0)
    {
        return null_mut::<Value>();
    }
    take(
        &raw mut k,
        size_of::<[i8; 16]>() - 1usize,
        null_mut::<Span>(),
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if same_key(
                k,
                *(&raw mut local_keys as *mut *mut i8).offset(i as isize),
                false,
            ) {
                return (&raw mut (*r).local as *mut Value).offset(i as isize);
            }
            i += 1;
        }
    }
    return null_mut::<Value>();
}

unsafe fn entry(r: *mut Reader, seq: u64, put0: bool, key: Span, val: Span) -> bool {
    if {
        let place = &raw mut (*r).entries;
        *place += 1;
        *place
    } > 2000000u32
        || seq > (18446744073709551615u64 >> 8)
    {
        return false;
    }
    let slot: *mut Value = if ((*r).indexed as i32) != 0 {
        template_slot(r, key)
    } else {
        local_slot(r, key)
    };
    if slot == (&raw mut (*r).database_id) && (put0 as i32) != 0 && (val.n == 0 || val.n > 8usize) {
        return false;
    }
    return (slot.is_null()
        || (keep_value(
            r,
            slot,
            seq,
            (if (put0 as i32) != 0 {
                val
            } else {
                zeroed::<Span>()
            }),
        ) as i32)
            != 0);
}

unsafe fn path_part(out: *mut u16, base: *mut u16, name: *mut u16) -> bool {
    return (!base.is_null()
        && (*base as i32) != 0
        && !name.is_null()
        && (*name as i32) != 0
        && wcslen(base) + wcslen(name) + 2usize <= 1024usize
        && swprintf(out, 1024usize, wide_ptr!("%ls\\%ls"), base, name) > 0);
}

unsafe fn profile_folder(out: *mut u16, base: *mut u16, name: *mut u16) -> bool {
    if !path_part(out, base, name) {
        return false;
    }
    let flags: u32 = GetFileAttributesW(out);
    return (flags & ((16 | 1024) as u32)) == 16u32;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Source {
    pub h: *mut c_void,
    pub size: usize,
}
unsafe fn close_source(s: *mut Source, ok: bool) -> bool {
    if !(*s).h.is_null() && (*s).h != ((-1i32 as i64) as *mut c_void) {
        CloseHandle((*s).h);
    }
    (*s) = zeroed::<Source>();
    return ok;
}

unsafe fn open_source(
    s: *mut Source,
    base: *mut u16,
    name: *mut u16,
    share: u32,
    limit: usize,
) -> bool {
    let mut path: [u16; 1024] = [0; 1024];
    (*s) = zeroed::<Source>();
    if !path_part(&raw mut path as *mut u16, base, name) {
        return false;
    }
    (*s).h = CreateFileW(
        &raw mut path as *mut u16,
        2147483648u32,
        share,
        null_mut::<_SECURITY_ATTRIBUTES>(),
        3u32,
        2097152u32,
        null_mut::<c_void>(),
    );
    if (*s).h == ((-1i32 as i64) as *mut c_void) {
        return false;
    }
    let mut info: _BY_HANDLE_FILE_INFORMATION = zeroed::<_BY_HANDLE_FILE_INFORMATION>();
    if GetFileInformationByHandle((*s).h, &raw mut info) == 0
        || (info.dwFileAttributes & ((16 | 1024) as u32)) != 0
        || info.nFileSizeHigh != 0
        || (info.nFileSizeLow as usize) > limit
    {
        return close_source(s, false);
    }
    (*s).size = info.nFileSizeLow as usize;
    return true;
}

unsafe fn read_at(r: *mut Reader, s: *mut Source, offset: usize, p: *mut u8, n: usize) -> bool {
    if offset > (*s).size || n > (*s).size - offset || n > (MAX_SCAN as usize) - (*r).io {
        return false;
    }
    (*r).io += n;
    let mut pos: _LARGE_INTEGER = zeroed::<_LARGE_INTEGER>();
    pos.QuadPart = offset as i64;
    let mut got: u32 = 0u32;
    return (SetFilePointerEx((*s).h, pos, null_mut::<_LARGE_INTEGER>(), 0u32) != 0
        && ReadFile(
            (*s).h,
            p as *mut c_void,
            n as u32,
            &raw mut got,
            null_mut::<_OVERLAPPED>(),
        ) != 0
        && (got as usize) == n);
}

unsafe fn crc_step(r: *mut Reader, crc: u32, b: u8) -> u32 {
    return (crc >> 8)
        ^ (*(&raw mut (*r).crc as *mut u32).offset(((crc ^ (b as u32)) & 255u32) as isize));
}

unsafe fn checksum(r: *mut Reader, stored: u32, s: Span, leading_byte: i32) -> bool {
    let mut crc: u32 = 4294967295u32;
    if leading_byte >= 0 {
        crc = crc_step(r, crc, leading_byte as u8);
    }
    {
        let mut i: usize = 0usize;
        while i < s.n {
            crc = crc_step(r, crc, *s.p.offset(i as isize));
            i += 1;
        }
    }
    crc = !crc;
    return stored == ((crc >> 15) | (crc << 17)) + 2726488792u32;
}

// Follow CURRENT and its version edits. File numbers come from parsed integers,
// never from paths contained in a record. Obsolete tables must stay obsolete.

unsafe fn version_edit(r: *mut Reader, mut s: Span) -> bool {
    while s.n != 0 {
        let mut tag: u64 = 0;
        let mut number0: u64 = 0;
        let mut unused: u64 = 0;
        if !varint(&raw mut s, &raw mut tag) {
            return false;
        }
        'cases2: {
            match tag {
                1 => {
                    if !read_span(&raw mut s, null_mut::<Span>()) {
                        return false;
                    }
                }
                2 | 3 | 4 | 9 => {
                    if !varint(&raw mut s, &raw mut number0) {
                        return false;
                    }
                    if tag == 2u64 {
                        (*r).log = number0;
                    }
                    if tag == 9u64 {
                        (*r).previous = number0;
                    }
                }
                5 => {
                    if !varint(&raw mut s, &raw mut unused)
                        || !read_span(&raw mut s, null_mut::<Span>())
                    {
                        return false;
                    }
                }
                6 | 7 => {
                    if !varint(&raw mut s, &raw mut unused)
                        || !varint(&raw mut s, &raw mut number0)
                        || number0 == 0
                    {
                        return false;
                    }
                    let mut i: i32 = 0;
                    while (i < (*r).count
                        && (*(&raw mut (*r).tables as *mut u64).offset(i as isize)) != number0)
                    {
                        i += 1;
                    }
                    if tag == 6u64 {
                        if i < (*r).count {
                            (*(&raw mut (*r).tables as *mut u64).offset(i as isize)) =
                                *(&raw mut (*r).tables as *mut u64).offset({
                                    let place = &raw mut (*r).count;
                                    *place -= 1;
                                    *place
                                }
                                    as isize);
                        }
                    } else {
                        if i == MAX_FILES
                            || !varint(&raw mut s, &raw mut unused)
                            || !read_span(&raw mut s, null_mut::<Span>())
                            || !read_span(&raw mut s, null_mut::<Span>())
                        {
                            return false;
                        }
                        if i == (*r).count {
                            (*(&raw mut (*r).tables as *mut u64).offset({
                                let place = &raw mut (*r).count;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = number0;
                        }
                    }
                    break 'cases2;
                }
                _ => {
                    return false;
                }
            }
        }
    }
    return true;
}

unsafe fn batch(r: *mut Reader, mut s: Span) -> bool {
    if s.n < 12usize {
        return false;
    }
    let mut seq: u64 = little(s.p, 8);
    let n: u32 = little(s.p.offset(8isize), 4) as u32;
    take(&raw mut s, 12usize, null_mut::<Span>());
    {
        let mut i: u32 = 0u32;
        while i < n {
            {
                let mut key: Span = zeroed::<Span>();
                let mut val: Span = zeroed::<Span>();
                if s.n == 0 {
                    return false;
                }
                let tag: u32 = *s.p as u32;
                take(&raw mut s, 1usize, null_mut::<Span>());
                if tag > 1u32
                    || !read_span(&raw mut s, &raw mut key)
                    || (tag != 0 && !read_span(&raw mut s, &raw mut val))
                    || !entry(
                        r,
                        {
                            let place = &raw mut seq;
                            let old = *place;
                            *place += 1;
                            old
                        },
                        tag == 1u32,
                        key,
                        val,
                    )
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return s.n == 0usize;
}

unsafe fn scan_log(r: *mut Reader, dir: *mut u16, name: *mut u16, manifest: bool) -> bool {
    let mut f: Source = zeroed::<Source>();
    if !open_source(
        &raw mut f,
        dir,
        name,
        1u32,
        (if (manifest as i32) != 0 {
            (8 * PROFILE_MB)
        } else {
            MAX_SCAN
        }) as usize,
    ) {
        return false;
    }
    let block: *mut u8 = malloc(LOG_BLOCK as usize) as *mut u8;
    let mut parts: *mut u8 = null_mut::<u8>();
    let mut ok: bool = !block.is_null() && (!manifest || f.size != 0);
    let mut pending: bool = false;
    let mut size: usize = 0usize;
    let mut cap: usize = 0usize;
    {
        let mut pos: usize = 0usize;
        while ((ok as i32) != 0 && pos < f.size) {
            {
                let mut len: usize = f.size - pos;
                if len > (LOG_BLOCK as usize) {
                    len = LOG_BLOCK as usize;
                }
                ok = read_at(r, &raw mut f, pos, block, len);
                let mut s: Span = Span { p: block, n: len };
                'cycle2: while (ok as i32) != 0 && s.n >= 7usize {
                    let check: u32 = little(s.p, 4) as u32;
                    let length: usize = little(s.p.offset(4isize), 2) as usize;
                    let kind: i32 = *s.p.offset(6isize) as i32;
                    if check == 0 && kind == 0 && length == 0 {
                        break 'cycle2;
                    }
                    take(&raw mut s, 7usize, null_mut::<Span>());
                    let mut piece: Span = zeroed::<Span>();
                    if (!take(&raw mut s, length, &raw mut piece)
                        || kind < 1
                        || kind > 4
                        || (pending as i32) != ((kind == 3 || kind == 4) as i32)
                        || !checksum(r, check, piece, kind)
                        || length > (MAX_RECORD as usize) - size)
                    {
                        ok = false;
                        break 'cycle2;
                    }
                    if kind != 1 {
                        let need: usize = size + length;
                        if length != 0 && (parts.is_null() || need > cap) {
                            cap = if need > ((MAX_RECORD / 2) as usize) {
                                (MAX_RECORD as usize)
                            } else {
                                (2usize * need)
                            };
                            let next: *mut u8 = realloc(parts as *mut c_void, cap) as *mut u8;
                            if next.is_null() {
                                ok = false;
                                break 'cycle2;
                            }
                            parts = next;
                        }
                        if length != 0 {
                            memcpy(
                                parts.offset(size as isize) as *mut c_void,
                                piece.p as *mut c_void,
                                length,
                            );
                        }
                        size = need;
                        pending = kind != 4;
                        if pending {
                            {
                                continue 'cycle2;
                            }
                        }
                        piece = Span { p: parts, n: size };
                        size = 0usize;
                    }
                    ok = (if (manifest as i32) != 0 {
                        (version_edit(r, piece) as i32)
                    } else {
                        (batch(r, piece) as i32)
                    }) != 0;
                }
                if ((ok as i32) != 0
                    && pos + len == f.size
                    && s.n != 0
                    && s.n < 7usize
                    && len < (LOG_BLOCK as usize))
                {
                    ok = false;
                }
            }
            pos += LOG_BLOCK as usize;
        }
    }
    free(block as *mut c_void);
    free(parts as *mut c_void);
    return close_source(&raw mut f, (ok as i32) != 0 && !pending);
}

// Raw Snappy blocks occur in both tables and serialized template values.

unsafe fn uncompress(
    r: *mut Reader,
    mut input: Span,
    decoded: *mut *mut u8,
    length: *mut usize,
) -> bool {
    let mut requested: u64 = 0;
    if !varint(&raw mut input, &raw mut requested)
        || requested == 0
        || requested > (MAX_RECORD as u64)
        || requested > (((MAX_SCAN as usize) - (*r).expanded) as u64)
    {
        return false;
    }
    let n: usize = requested as usize;
    let mut pos: usize = 0usize;
    (*r).expanded += n;
    let out: *mut u8 = malloc(n) as *mut u8;
    if out.is_null() {
        return false;
    }
    'cycle1: while input.n != 0 && pos < n {
        let tag: i32 = *input.p as i32;
        take(&raw mut input, 1usize, null_mut::<Span>());
        let op: i32 = tag & 3;
        let mut len: usize = ((tag >> 2) as usize) + 1usize;
        if op == 0 {
            if len > 60usize {
                let extra: i32 = (len as i32) - 60;
                if (input.n < (extra as usize)) {
                    break 'cycle1;
                }
                let literal: u64 = little(input.p, extra) + 1u64;
                if literal > ((n - pos) as u64) {
                    break 'cycle1;
                }
                len = literal as usize;
                take(&raw mut input, extra as usize, null_mut::<Span>());
            }
            let mut literal: Span = zeroed::<Span>();
            if len > n - pos || !take(&raw mut input, len, &raw mut literal) {
                break 'cycle1;
            }
            memcpy(
                out.offset(pos as isize) as *mut c_void,
                literal.p as *mut c_void,
                len,
            );
        } else {
            let extra: i32 = 1 << (op - 1);
            if (input.n < (extra as usize)) {
                break 'cycle1;
            }
            let mut back: usize = little(input.p, extra) as usize;
            take(&raw mut input, extra as usize, null_mut::<Span>());
            if op == 1 {
                len = (4 + ((tag >> 2) & 7)) as usize;
                back |= (((tag & 224) as usize) << 3);
            }
            let end: usize = pos + len;
            if back == 0 || back > pos || end > n {
                break 'cycle1;
            }
            while pos < end {
                (*out.offset(pos as isize)) = *out.offset((pos - back) as isize);
                pos += 1;
            }
            {
                continue 'cycle1;
            }
        }
        pos += len;
    }
    if pos != n || input.n != 0 {
        free(out as *mut c_void);
        return false;
    }
    (*decoded) = out;
    (*length) = n;
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Block {
    pub offset: usize,
    pub size: usize,
}
unsafe fn handle(s: *mut Span, limit: usize, b: *mut Block) -> bool {
    let mut start: u64 = 0;
    let mut size: u64 = 0;
    if !varint(s, &raw mut start)
        || !varint(s, &raw mut size)
        || start > (limit as u64)
        || size > (MAX_RECORD as u64)
        || size + 5u64 > ((limit - (start as usize)) as u64)
    {
        return false;
    }
    (*b) = Block {
        offset: start as usize,
        size: size as usize,
    };
    return true;
}

unsafe fn load_block(r: *mut Reader, file: *mut Source, b: Block, len: *mut usize) -> *mut u8 {
    let p: *mut u8 = malloc(b.size + 5usize) as *mut u8;
    if p.is_null() {
        return null_mut::<u8>();
    }
    if (read_at(r, file, b.offset, p, b.size + 5usize) as i32) != 0
        && (checksum(
            r,
            little(p.offset(b.size as isize).offset(1isize), 4) as u32,
            Span {
                p: p,
                n: b.size + 1usize,
            },
            -1i32,
        ) as i32)
            != 0
    {
        if (*p.offset(b.size as isize) as i32) == 0 {
            (*len) = b.size;
            return p;
        }
        let mut result: *mut u8 = null_mut::<u8>();
        if (*p.offset(b.size as isize) as i32) == 1
            && (uncompress(r, Span { p: p, n: b.size }, &raw mut result, len) as i32) != 0
        {
            free(p as *mut c_void);
            return result;
        }
    }
    free(p as *mut c_void);
    return null_mut::<u8>();
}

// An index block contains handles for data blocks, never another index.

unsafe fn visit_block(r: *mut Reader, f: *mut Source, block: Block, index: bool) -> bool {
    let mut length: usize = 0usize;
    let data: *mut u8 = load_block(r, f, block, &raw mut length);
    if data.is_null() {
        return false;
    }
    let restarts: usize = (if length < 4usize {
        0usize
    } else {
        (little(data.offset(length as isize).offset(-4isize), 4) as usize)
    });
    if restarts == 0 || restarts > (length - 4usize) / 4usize {
        free(data as *mut c_void);
        return false;
    }
    let mut s: Span = Span {
        p: data,
        n: length - 4usize * (restarts + 1usize),
    };
    let mut key: [u8; 1024] = [0; 1024];
    let mut prefix: usize = 0usize;
    let mut ok: bool = true;
    'cycle1: while s.n != 0 && (ok as i32) != 0 {
        let mut common: u64 = 0;
        let mut tail: u64 = 0;
        let mut n: u64 = 0;
        let mut suffix: Span = zeroed::<Span>();
        let mut value: Span = zeroed::<Span>();
        if !varint(&raw mut s, &raw mut common)
            || common > (prefix as u64)
            || !varint(&raw mut s, &raw mut tail)
            || tail > (MAX_RECORD as u64)
            || !varint(&raw mut s, &raw mut n)
            || n > (MAX_RECORD as u64)
            || !take(&raw mut s, tail as usize, &raw mut suffix)
            || !take(&raw mut s, n as usize, &raw mut value)
        {
            ok = false;
            break 'cycle1;
        }
        prefix = (common as usize) + suffix.n;
        if index {
            let mut b: Block = zeroed::<Block>();
            ok = (handle(&raw mut value, block.offset, &raw mut b) as i32) != 0
                && value.n == 0
                && (visit_block(r, f, b, false) as i32) != 0;
        } else {
            if (common < (size_of::<[u8; 1024]>() as u64) && tail != 0) {
                let room: usize = (size_of::<[u8; 1024]>() - (common as usize));
                memcpy(
                    (&raw mut key as *mut u8).offset((common as usize) as isize) as *mut c_void,
                    suffix.p as *mut c_void,
                    if suffix.n < room { suffix.n } else { room },
                );
            }
            if prefix > size_of::<[u8; 1024]>() {
                {
                    continue 'cycle1;
                }
            }
            if prefix < 8usize {
                ok = false;
                break 'cycle1;
            }
            let tag: u64 = little(
                (&raw mut key as *mut u8)
                    .offset(prefix as isize)
                    .offset(-8isize),
                8,
            );
            ok = ((tag & 255u64) <= 1u64
                && (entry(
                    r,
                    tag >> 8,
                    (tag & 1u64) != 0u64,
                    Span {
                        p: &raw mut key as *mut u8,
                        n: prefix - 8usize,
                    },
                    value,
                ) as i32)
                    != 0);
        }
    }
    free(data as *mut c_void);
    return ok;
}

unsafe fn table(r: *mut Reader, dir: *mut u16, number0: u64) -> bool {
    let mut name: [u16; 64] = [0; 64];
    swprintf(
        &raw mut name as *mut u16,
        (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%06llu.ldb"),
        number0,
    );
    let mut f: Source = zeroed::<Source>();
    if !open_source(
        &raw mut f,
        dir,
        &raw mut name as *mut u16,
        1u32,
        MAX_SCAN as usize,
    ) {
        swprintf(
            &raw mut name as *mut u16,
            (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%06llu.sst"),
            number0,
        );
        if !open_source(
            &raw mut f,
            dir,
            &raw mut name as *mut u16,
            1u32,
            MAX_SCAN as usize,
        ) {
            return false;
        }
    }
    let mut footer: [u8; 48] = [0; 48];
    let mut meta: Block = zeroed::<Block>();
    let mut index: Block = zeroed::<Block>();
    let mut s: Span = Span {
        p: &raw mut footer as *mut u8,
        n: 40usize,
    };
    let ok: bool = (f.size >= size_of::<[u8; 48]>()
        && (read_at(
            r,
            &raw mut f,
            f.size - size_of::<[u8; 48]>(),
            &raw mut footer as *mut u8,
            size_of::<[u8; 48]>(),
        ) as i32)
            != 0
        && little((&raw mut footer as *mut u8).offset(40isize), 8) == 15800726617472432983u64
        && (handle(&raw mut s, f.size - size_of::<[u8; 48]>(), &raw mut meta) as i32) != 0
        && (handle(&raw mut s, f.size - size_of::<[u8; 48]>(), &raw mut index) as i32) != 0
        && (visit_block(r, &raw mut f, index, true) as i32) != 0);
    return close_source(&raw mut f, ok);
}

unsafe fn current_version(r: *mut Reader, dir: *mut u16) -> bool {
    let mut current: Source = zeroed::<Source>();
    if !open_source(&raw mut current, dir, wide_ptr!("CURRENT"), 1u32, 48usize) {
        return false;
    }
    let mut data: [u8; 48] = [0; 48];
    let mut manifest: [u16; 48] = [0; 48];
    let n: usize = current.size;
    let mut ok: bool = n >= 11usize
        && (read_at(r, &raw mut current, 0usize, &raw mut data as *mut u8, n) as i32) != 0;
    close_source(&raw mut current, ok);
    if !ok
        || memcmp(
            (&raw mut data as *mut u8) as *mut c_void,
            c"MANIFEST-".as_ptr().cast_mut() as *mut c_void,
            9usize,
        ) != 0
        || (*(&raw mut data as *mut u8).offset((n - 1usize) as isize) as i32) != 10
    {
        return false;
    }
    {
        let mut i: usize = 0usize;
        while i < n - 1usize {
            {
                if (i >= 9usize
                    && ((*(&raw mut data as *mut u8).offset(i as isize) as i32) < 48
                        || (*(&raw mut data as *mut u8).offset(i as isize) as i32) > 57))
                {
                    return false;
                }
                (*(&raw mut manifest as *mut u16).offset(i as isize)) =
                    *(&raw mut data as *mut u8).offset(i as isize) as u16;
            }
            i += 1;
        }
    }
    (*(&raw mut manifest as *mut u16).offset((n - 1usize) as isize)) = 0u16;
    if !scan_log(r, dir, &raw mut manifest as *mut u16, true) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < (*r).count {
            if !table(
                r,
                dir,
                *(&raw mut (*r).tables as *mut u64).offset(i as isize),
            ) {
                return false;
            }
            i += 1;
        }
    }
    let mut pattern: [u16; 1024] = [0; 1024];
    if !path_part(&raw mut pattern as *mut u16, dir, wide_ptr!("*.log")) {
        return false;
    }
    let mut fd: _WIN32_FIND_DATAW = zeroed::<_WIN32_FIND_DATAW>();
    let scan: *mut c_void = FindFirstFileW(&raw mut pattern as *mut u16, &raw mut fd);
    if scan == ((-1i32 as i64) as *mut c_void) {
        return GetLastError() == 2u32;
    }
    let mut files: i32 = 0;
    'cycle3: loop {
        {
            let name: *mut u16 = &raw mut fd.cFileName as *mut u16;
            let digits: usize = wcsspn(name, wide_ptr!("0123456789"));
            if digits == 0
                || digits > 19usize
                || _wcsicmp(name.offset(digits as isize), wide_ptr!(".log")) != 0
            {
                {
                    if FindNextFileW(scan, &raw mut fd) == 0 {
                        break;
                    }
                    continue 'cycle3;
                }
            }
            let number0: u64 = _wcstoui64(name, null_mut::<*mut u16>(), 10);
            if number0 >= (*r).log || (number0 != 0 && number0 == (*r).previous) {
                ok = ({
                    let place = &raw mut files;
                    *place += 1;
                    *place
                } <= MAX_FILES
                    && (scan_log(r, dir, name, false) as i32) != 0);
            }
            if !ok {
                break 'cycle3;
            }
        }
        if FindNextFileW(scan, &raw mut fd) == 0 {
            break;
        }
    }
    if ok {
        ok = GetLastError() == 18u32;
    }
    FindClose(scan);
    return ok;
}

// Decode only JSON strings written by Open Architect. A structured clone
// containing an object, script, file handle or arbitrary blob is ineligible.

unsafe fn text_json(s: Span, encoding: i32) -> *mut Json {
    if s.n == 0 || s.n > ((32u32 * 1024u32 * 1024u32) as usize) {
        return null_mut::<Json>();
    }
    if encoding == 83 {
        return parse(s.p as *mut i8, s.n);
    }
    let wide0: bool = encoding == 99 || encoding == 0;
    if (wide0 as i32) != 0 && (s.n & 1usize) != 0 {
        return null_mut::<Json>();
    }
    let n: i32 = (if (wide0 as i32) != 0 {
        (s.n / 2usize)
    } else {
        s.n
    }) as i32;
    let w: *mut u16 = (malloc(((n as usize) * size_of::<u16>())) as *mut u16);
    if w.is_null() {
        return null_mut::<Json>();
    }
    if wide0 {
        memcpy(w as *mut c_void, s.p as *mut c_void, s.n);
    } else {
        {
            let mut i: i32 = 0;
            while i < n {
                (*w.offset(i as isize)) = *s.p.offset(i as isize) as u16;
                i += 1;
            }
        }
    }
    let len: i32 = WideCharToMultiByte(
        65001u32,
        128u32,
        w,
        n,
        null_mut::<i8>(),
        0,
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    let u: *mut i8 = ((if (len > 0 && (len as u32) <= 32u32 * 1024u32 * 1024u32) {
        malloc(len as usize)
    } else {
        null_mut::<c_void>()
    }) as *mut i8);
    let mut result: *mut Json = null_mut::<Json>();
    if !u.is_null()
        && WideCharToMultiByte(
            65001u32,
            128u32,
            w,
            n,
            u,
            len,
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == len
    {
        result = parse(u, len as usize);
    }
    free(w as *mut c_void);
    free(u as *mut c_void);
    return result;
}

unsafe fn tag_is(s: *mut Span, tag: u8) -> bool {
    return ((*s).n != 0
        && (*(*s).p as i32) == (tag as i32)
        && (take(s, 1usize, null_mut::<Span>()) as i32) != 0);
}

unsafe fn clone_string(mut s: Span) -> *mut Json {
    let mut version: u64 = 0;
    if !tag_is(&raw mut s, 255u8) || !varint(&raw mut s, &raw mut version) {
        return null_mut::<Json>();
    }
    if tag_is(&raw mut s, 254u8) {
        let mut trailer: Span = zeroed::<Span>();
        if !take(&raw mut s, 12usize, &raw mut trailer)
            || little(trailer.p, 8) != 0
            || little(trailer.p.offset(8isize), 4) != 0
        {
            return null_mut::<Json>();
        }
    }
    if (tag_is(&raw mut s, 255u8) as i32) != 0 && !varint(&raw mut s, &raw mut version) {
        return null_mut::<Json>();
    }
    while tag_is(&raw mut s, 0u8) {}
    if s.n == 0 {
        return null_mut::<Json>();
    }
    let encoding: i32 = *s.p as i32;
    take(&raw mut s, 1usize, null_mut::<Span>());
    let mut content: Span = zeroed::<Span>();
    if (encoding != 34 && encoding != 99 && encoding != 83)
        || !read_span(&raw mut s, &raw mut content)
        || (s.n != 0 && !tag_is(&raw mut s, 0u8))
        || s.n != 0
    {
        return null_mut::<Json>();
    }
    return text_json(content, encoding);
}

unsafe fn template_blob(
    r: *mut Reader,
    base: *mut u16,
    d: *mut TemplateDB,
    mut ref_: Span,
    size: *mut usize,
) -> *mut u8 {
    let mut len: u64 = 0;
    let mut index: u64 = 0;
    let mut number0: u64 = 0;
    let mut type_len: u64 = 0;
    let mut bytes: u64 = 0;
    let mut meta: Span = Span {
        p: (*d).blob.p,
        n: (*d).blob.n,
    };
    if (!varint(&raw mut ref_, &raw mut len)
        || len == 0
        || len > (MAX_RECORD as u64)
        || !varint(&raw mut ref_, &raw mut index)
        || index != 0
        || ref_.n != 0
        || !tag_is(&raw mut meta, 0u8)
        || !varint(&raw mut meta, &raw mut number0)
        || number0 == 0
        || number0 > (9223372036854775807i64 as u64)
        || !varint(&raw mut meta, &raw mut type_len)
        || type_len > 128u64
        || !take(
            &raw mut meta,
            2usize * (type_len as usize),
            null_mut::<Span>(),
        )
        || !varint(&raw mut meta, &raw mut bytes)
        || bytes != len
        || meta.n != 0)
    {
        return null_mut::<u8>();
    }
    let mut blobs: [u16; 1024] = [0; 1024];
    let mut folder0: [u16; 1024] = [0; 1024];
    let mut group: [u16; 1024] = [0; 1024];
    let mut dir: [u16; 32] = [0; 32];
    let mut subdir: [u16; 8] = [0; 8];
    let mut name: [u16; 32] = [0; 32];
    swprintf(
        &raw mut dir as *mut u16,
        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%llx"),
        (*d).number,
    );
    swprintf(
        &raw mut subdir as *mut u16,
        (((size_of::<[u16; 8]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%02x"),
        ((number0 >> 8) & 255u64) as u32,
    );
    swprintf(
        &raw mut name as *mut u16,
        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%llx"),
        number0,
    );
    let mut f: Source = zeroed::<Source>();
    if !profile_folder(
        &raw mut blobs as *mut u16,
        base,
        wide_ptr!("file__0.indexeddb.blob"),
    ) || !profile_folder(
        &raw mut folder0 as *mut u16,
        &raw mut blobs as *mut u16,
        &raw mut dir as *mut u16,
    ) || !profile_folder(
        &raw mut group as *mut u16,
        &raw mut folder0 as *mut u16,
        &raw mut subdir as *mut u16,
    ) || !open_source(
        &raw mut f,
        &raw mut group as *mut u16,
        &raw mut name as *mut u16,
        1u32,
        len as usize,
    ) {
        return null_mut::<u8>();
    }
    let mut p: *mut u8 = ((if f.size == (len as usize) {
        malloc(f.size)
    } else {
        null_mut::<c_void>()
    }) as *mut u8);
    if !p.is_null() && (read_at(r, &raw mut f, 0usize, p, f.size) as i32) != 0 {
        (*size) = f.size;
    } else {
        free(p as *mut c_void);
        p = null_mut::<u8>();
    }
    close_source(&raw mut f, true);
    return p;
}

unsafe fn template_list(r: *mut Reader, base: *mut u16, d: *mut TemplateDB) -> *mut Json {
    let mut s: Span = Span {
        p: (*d).templates.p,
        n: (*d).templates.n,
    };
    let mut version: u64 = 0;
    if !varint(&raw mut s, &raw mut version) {
        return null_mut::<Json>();
    }
    let mut blob: *mut u8 = null_mut::<u8>();
    let mut decoded: *mut u8 = null_mut::<u8>();
    if s.n >= 3usize
        && memcmp(
            s.p as *mut c_void,
            c"\xff\x11\x01".as_ptr().cast_mut() as *mut c_void,
            3usize,
        ) == 0
    {
        take(&raw mut s, 3usize, null_mut::<Span>());
        blob = template_blob(r, base, d, s, &raw mut s.n);
        s.p = blob;
        if blob.is_null() {
            return null_mut::<Json>();
        }
    }
    if s.n >= 3usize
        && memcmp(
            s.p as *mut c_void,
            c"\xff\x11\x02".as_ptr().cast_mut() as *mut c_void,
            3usize,
        ) == 0
    {
        take(&raw mut s, 3usize, null_mut::<Span>());
        let mut length: usize = 0usize;
        if !uncompress(r, s, &raw mut decoded, &raw mut length) {
            free(blob as *mut c_void);
            return null_mut::<Json>();
        }
        s = Span {
            p: decoded,
            n: length,
        };
    }
    let result: *mut Json = clone_string(s);
    free(decoded as *mut c_void);
    free(blob as *mut c_void);
    return result;
}

unsafe fn release_reader(r: *mut Reader) {
    discard_value(&raw mut (*r).database_id);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            discard_value((&raw mut (*r).local as *mut Value).offset(i as isize));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*r).databases {
            {
                let d: *mut TemplateDB = (&raw mut (*r).db as *mut TemplateDB).offset(i as isize);
                discard_value(&raw mut (*d).name);
                discard_value(&raw mut (*d).store);
                discard_value(&raw mut (*d).templates);
                discard_value(&raw mut (*d).blob);
            }
            i += 1;
        }
    }
    free(r as *mut c_void);
}

unsafe fn decode_profile(r: *mut Reader, base: *mut u16, result: *mut Json) -> bool {
    let mut complete: bool = true;
    if (*r).indexed {
        let mut current: *mut TemplateDB = null_mut::<TemplateDB>();
        let mapping: Value = (*r).database_id;
        if mapping.sequence != 0 && mapping.n == 0 {
            return true;
        }
        let selected: u64 = little(mapping.p, mapping.n as i32);
        if mapping.sequence != 0 && (selected == 0 || selected > (9223372036854775807i64 as u64)) {
            return false;
        }
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*r).databases {
                {
                    let d: *mut TemplateDB =
                        (&raw mut (*r).db as *mut TemplateDB).offset(i as isize);
                    if !same_key(
                        Span {
                            p: (*d).store.p,
                            n: (*d).store.n,
                        },
                        c"kv".as_ptr().cast_mut(),
                        true,
                    ) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let named: bool = same_key(
                        Span {
                            p: (*d).name.p,
                            n: (*d).name.n,
                        },
                        c"house-designer".as_ptr().cast_mut(),
                        true,
                    );
                    if selected != 0 {
                        if (*d).number != selected {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        if (*d).name.n != 0 && !named {
                            return false;
                        }
                        current = d;
                        break 'cycle1;
                    }
                    if (named as i32) != 0
                        && (current.is_null() || (*d).name.sequence > (*current).name.sequence)
                    {
                        current = d;
                    }
                }
                i += 1;
            }
        }
        if !current.is_null() && (*current).templates.n != 0 {
            let list: *mut Json = template_list(r, base, current);
            if list.is_null() || (*list).kind != ARRAY {
                drop(list);
                return false;
            }
            put(result, c"idb:templates".as_ptr().cast_mut(), list);
        }
    } else {
        {
            let mut i: i32 = 0;
            'cycle2: while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let v0: *mut Value = (&raw mut (*r).local as *mut Value).offset(i as isize);
                    if (*v0).n == 0 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let encoding: u8 = *(*v0).p;
                    let j: *mut Json = (if ((encoding as i32) < 2) {
                        text_json(
                            Span {
                                p: (*v0).p.offset(1isize),
                                n: (*v0).n - 1usize,
                            },
                            encoding as i32,
                        )
                    } else {
                        null_mut::<Json>()
                    });
                    let name: *mut i8 = *(&raw mut local_keys as *mut *mut i8).offset(i as isize);
                    let expected: i32 = if strcmp(name, c"user-materials".as_ptr().cast_mut()) == 0
                        || !strstr(name, c"templates".as_ptr().cast_mut()).is_null()
                    {
                        ARRAY
                    } else {
                        OBJECT
                    };
                    if j.is_null() || (*j).kind != expected {
                        drop(j);
                        complete = false;
                    } else {
                        put(result, name, j);
                    }
                }
                i += 1;
            }
        }
    }
    return complete;
}

unsafe fn database(source: *mut u16, result: *mut Json, indexed: bool) -> bool {
    let mut base: [u16; 1024] = [0; 1024];
    let mut dir: [u16; 1024] = [0; 1024];
    if !profile_folder(
        &raw mut base as *mut u16,
        source,
        if (indexed as i32) != 0 {
            wide_ptr!("IndexedDB")
        } else {
            wide_ptr!("Local Storage")
        },
    ) || !profile_folder(
        &raw mut dir as *mut u16,
        &raw mut base as *mut u16,
        if (indexed as i32) != 0 {
            wide_ptr!("file__0.indexeddb.leveldb")
        } else {
            wide_ptr!("leveldb")
        },
    ) {
        return true;
    }
    let mut lock: Source = zeroed::<Source>();
    if !open_source(
        &raw mut lock,
        &raw mut dir as *mut u16,
        wide_ptr!("LOCK"),
        0u32,
        4096usize,
    ) && GetLastError() != 2u32
    {
        return false;
    }
    let r: *mut Reader = (calloc(1usize, size_of::<Reader>()) as *mut Reader);
    if r.is_null() {
        return close_source(&raw mut lock, false);
    }
    {
        let mut i: u32 = 0u32;
        while i < 256u32 {
            {
                let mut c: u32 = i;
                {
                    let mut j: i32 = 0;
                    while j < 8 {
                        c = (c >> 1) ^ (if (c & 1u32) != 0 { 2197175160u32 } else { 0u32 });
                        j += 1;
                    }
                }
                (*(&raw mut (*r).crc as *mut u32).offset(i as isize)) = c;
            }
            i += 1;
        }
    }
    (*r).indexed = indexed;
    let ok: bool = (current_version(r, &raw mut dir as *mut u16) as i32) != 0
        && (decode_profile(r, &raw mut base as *mut u16, result) as i32) != 0;
    release_reader(r);
    return close_source(&raw mut lock, ok);
}

#[no_mangle]
pub unsafe extern "C" fn read_earlier_profile(source: *mut u16, partial: *mut bool) -> *mut Json {
    let result: *mut Json = node(OBJECT);
    let local: bool = database(source, result, false);
    let indexed: bool = database(source, result, true);
    (*partial) = !local || !indexed;
    return result;
}

// Keep the current undo, recovery, file history and archive policies. Never
// transfer startup requests, window handles or paths into the live session.

unsafe fn portable_key(key: *mut i8) -> bool {
    static mut keys: [*mut i8; 73] = unsafe {
        [
            c"angleSnaps".as_ptr().cast_mut(),
            c"angleStep".as_ptr().cast_mut(),
            c"arcCreationMode".as_ptr().cast_mut(),
            c"axesFixed".as_ptr().cast_mut(),
            c"axesFloating".as_ptr().cast_mut(),
            c"axesOrigin".as_ptr().cast_mut(),
            c"cameraBar".as_ptr().cast_mut(),
            c"contextMenus".as_ptr().cast_mut(),
            c"crosshairSize".as_ptr().cast_mut(),
            c"crosshairs".as_ptr().cast_mut(),
            c"defaultMetricTemplate".as_ptr().cast_mut(),
            c"defaultTemplate".as_ptr().cast_mut(),
            c"dialogLastPanel".as_ptr().cast_mut(),
            c"dialogMemory".as_ptr().cast_mut(),
            c"dialogPreview".as_ptr().cast_mut(),
            c"dimSeparationSnaps".as_ptr().cast_mut(),
            c"displayGrid".as_ptr().cast_mut(),
            c"doorWindowLibrary".as_ptr().cast_mut(),
            c"editDisplay".as_ptr().cast_mut(),
            c"estimatingList".as_ptr().cast_mut(),
            c"estimatingListSpec".as_ptr().cast_mut(),
            c"estimatingMasterList".as_ptr().cast_mut(),
            c"grid".as_ptr().cast_mut(),
            c"gridSnaps".as_ptr().cast_mut(),
            c"hotkeyPreset".as_ptr().cast_mut(),
            c"hotkeys".as_ptr().cast_mut(),
            c"ifc".as_ptr().cast_mut(),
            c"interfaceTheme".as_ptr().cast_mut(),
            c"layerColumns".as_ptr().cast_mut(),
            c"layersSelectedOnly".as_ptr().cast_mut(),
            c"layersTree".as_ptr().cast_mut(),
            c"layersUsedOnly".as_ptr().cast_mut(),
            c"layoutDrawingSheet".as_ptr().cast_mut(),
            c"libraryBrowser".as_ptr().cast_mut(),
            c"lighting".as_ptr().cast_mut(),
            c"materials".as_ptr().cast_mut(),
            c"menuShowIcons".as_ptr().cast_mut(),
            c"monochrome".as_ptr().cast_mut(),
            c"newPlanUnits".as_ptr().cast_mut(),
            c"objectSnaps".as_ptr().cast_mut(),
            c"paletteFamily".as_ptr().cast_mut(),
            c"panelDisplay".as_ptr().cast_mut(),
            c"panoSize".as_ptr().cast_mut(),
            c"perpendicular".as_ptr().cast_mut(),
            c"polygonRoom".as_ptr().cast_mut(),
            c"recordPath".as_ptr().cast_mut(),
            c"renderingBar".as_ptr().cast_mut(),
            c"scrollDistance".as_ptr().cast_mut(),
            c"showAbove".as_ptr().cast_mut(),
            c"showBelow".as_ptr().cast_mut(),
            c"showGrid".as_ptr().cast_mut(),
            c"showLineWeights".as_ptr().cast_mut(),
            c"showSidebar".as_ptr().cast_mut(),
            c"showSnap".as_ptr().cast_mut(),
            c"showStatusBar".as_ptr().cast_mut(),
            c"showToolbars".as_ptr().cast_mut(),
            c"sideWindows".as_ptr().cast_mut(),
            c"stairs".as_ptr().cast_mut(),
            c"startEndIndicators".as_ptr().cast_mut(),
            c"statusFields".as_ptr().cast_mut(),
            c"stopWhenConnected".as_ptr().cast_mut(),
            c"templates".as_ptr().cast_mut(),
            c"temporaryDimensions".as_ptr().cast_mut(),
            c"toolPalette".as_ptr().cast_mut(),
            c"toolbarArrangement".as_ptr().cast_mut(),
            c"toolbarButtonSize".as_ptr().cast_mut(),
            c"toolbarConfig".as_ptr().cast_mut(),
            c"toolbarMode".as_ptr().cast_mut(),
            c"toolbarsHidden".as_ptr().cast_mut(),
            c"video".as_ptr().cast_mut(),
            c"viewColors".as_ptr().cast_mut(),
            c"wallFill".as_ptr().cast_mut(),
            c"walls".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 73]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(key, *(&raw mut keys as *mut *mut i8).offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn profile_preferences(data: *mut Json) -> *mut Json {
    let prefs: *mut Json = get(data, c"prefs".as_ptr().cast_mut());
    let values: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(prefs) {
            {
                let item: *mut Json = at(prefs, i);
                if (*item).kind != NIL && (portable_key((*item).key) as i32) != 0 {
                    put(values, (*item).key, copy(item));
                }
            }
            i += 1;
        }
    }
    if get(values, c"newPlanUnits".as_ptr().cast_mut()).is_null()
        && (*text(prefs, c"units".as_ptr().cast_mut()) as i32) != 0
    {
        let metric: bool = (is(
            prefs,
            c"units".as_ptr().cast_mut(),
            c"mm".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                prefs,
                c"units".as_ptr().cast_mut(),
                c"cm".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                prefs,
                c"units".as_ptr().cast_mut(),
                c"m".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        setstr(
            values,
            c"newPlanUnits".as_ptr().cast_mut(),
            if (metric as i32) != 0 {
                c"metric".as_ptr().cast_mut()
            } else {
                c"imperial".as_ptr().cast_mut()
            },
        );
    }
    let mut old: [*mut i8; 2] = [
        c"chiefShowToolbars".as_ptr().cast_mut(),
        c"chiefShowStatusBar".as_ptr().cast_mut(),
    ];
    let mut current: [*mut i8; 2] = [
        c"showToolbars".as_ptr().cast_mut(),
        c"showStatusBar".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            if get(
                values,
                *(&raw mut current as *mut *mut i8).offset(i as isize),
            )
            .is_null()
                && !get(prefs, *(&raw mut old as *mut *mut i8).offset(i as isize)).is_null()
            {
                setbool(
                    values,
                    *(&raw mut current as *mut *mut i8).offset(i as isize),
                    option(
                        prefs,
                        *(&raw mut old as *mut *mut i8).offset(i as isize),
                        true,
                    ),
                );
            }
            i += 1;
        }
    }
    if !get(data, c"toolbar-last-used".as_ptr().cast_mut()).is_null() {
        put(
            values,
            c"lastChildTools".as_ptr().cast_mut(),
            copy(get(data, c"toolbar-last-used".as_ptr().cast_mut())),
        );
    }
    return values;
}

unsafe fn preference_changes(dest: *mut Json, incoming: *mut Json, replace: bool) -> i32 {
    let mut changes: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(incoming) {
            {
                let item: *mut Json = at(incoming, i);
                let old: *mut Json = get(dest, (*item).key);
                if !old.is_null() && (!replace || json_stamp(0u64, old) == json_stamp(0u64, item)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp((*item).key, c"defaultTemplate".as_ptr().cast_mut()) == 0
                    || strcmp((*item).key, c"defaultMetricTemplate".as_ptr().cast_mut()) == 0
                {
                    let mut t: *mut Json = find_id(
                        get(app.lib.data, c"templates".as_ptr().cast_mut()),
                        str(item),
                    );
                    if t.is_null() {
                        t = find_id(get(app.templates, c"items".as_ptr().cast_mut()), str(item));
                    }
                    if t.is_null()
                        || get(t, c"plan".as_ptr().cast_mut()).is_null()
                        || (metric_plan(get(t, c"plan".as_ptr().cast_mut())) as i32)
                            != ((strcmp((*item).key, c"defaultMetricTemplate".as_ptr().cast_mut())
                                == 0) as i32)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                put(dest, (*item).key, copy(item));
                changes += 1;
            }
            i += 1;
        }
    }
    return changes;
}

unsafe fn add_template(items: *mut Json, source: *mut Json) -> bool {
    let p: *mut Json = get(source, c"plan".as_ptr().cast_mut());
    if p.is_null()
        || (*p).kind != OBJECT
        || (*id(source)) == 0
        || strlen(id(source)) > 240usize
        || (*text(source, c"name".as_ptr().cast_mut())) == 0
        || strlen(text(source, c"name".as_ptr().cast_mut())) > 1023usize
        || count(items) >= 32
        || !find_id(
            get(app.lib.data, c"templates".as_ptr().cast_mut()),
            id(source),
        )
        .is_null()
        || !find_id(items, id(source)).is_null()
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(items) {
            if _stricmp(
                text(at(items, i), c"name".as_ptr().cast_mut()),
                text(source, c"name".as_ptr().cast_mut()),
            ) == 0
            {
                return false;
            }
            i += 1;
        }
    }
    let d: *mut Document = (calloc(1usize, size_of::<Document>()) as *mut Document);
    if d.is_null() {
        return false;
    }
    let candidate: *mut Json = copy(p);
    if (is(
        source,
        c"units".as_ptr().cast_mut(),
        c"metric".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            source,
            c"units".as_ptr().cast_mut(),
            c"imperial".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            candidate,
            c"units".as_ptr().cast_mut(),
            text(source, c"units".as_ptr().cast_mut()),
        );
    }
    let ok: bool = load_doc(d, candidate);
    if ok {
        let t: *mut Json = push(items, node(OBJECT));
        setstr(t, c"id".as_ptr().cast_mut(), id(source));
        setstr(
            t,
            c"name".as_ptr().cast_mut(),
            text(source, c"name".as_ptr().cast_mut()),
        );
        setstr(
            t,
            c"units".as_ptr().cast_mut(),
            if (metric_plan((*d).plan) as i32) != 0 {
                c"metric".as_ptr().cast_mut()
            } else {
                c"imperial".as_ptr().cast_mut()
            },
        );
        setstr(
            t,
            c"description".as_ptr().cast_mut(),
            text(source, c"description".as_ptr().cast_mut()),
        );
        setstr(
            t,
            c"created".as_ptr().cast_mut(),
            text(source, c"created".as_ptr().cast_mut()),
        );
        put(t, c"plan".as_ptr().cast_mut(), copy((*d).plan));
    }
    release_doc(d);
    free(d as *mut c_void);
    return ok;
}

unsafe fn add_defaults(library: *mut Json, defaults: *mut Json) -> i32 {
    let mut added: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"metric".as_ptr().cast_mut()
                } else {
                    c"imperial".as_ptr().cast_mut()
                };
                let mut source: *mut Json = get(defaults, key);
                if source.is_null()
                    && !get(defaults, c"settings".as_ptr().cast_mut()).is_null()
                    && (metric_plan(defaults) as i32) == ((i != 0) as i32)
                {
                    source = defaults;
                }
                let s: *mut Json = get(source, c"settings".as_ptr().cast_mut());
                if s.is_null() || (*s).kind != OBJECT || !get(library, key).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: *mut Json = put(library, key, node(OBJECT));
                put(t, c"settings".as_ptr().cast_mut(), copy(s));
                setstr(t, c"units".as_ptr().cast_mut(), key);
                setstr(
                    t,
                    c"saved".as_ptr().cast_mut(),
                    text(source, c"saved".as_ptr().cast_mut()),
                );
                let walls: *mut Json = get(source, c"wallTypes".as_ptr().cast_mut());
                if !walls.is_null() && (*walls).kind == ARRAY && count(walls) <= MAX_WALL_TYPES {
                    put(t, c"wallTypes".as_ptr().cast_mut(), copy(walls));
                }
                added += 1;
            }
            i += 1;
        }
    }
    return added;
}

unsafe fn add_material(catalog: *mut Json, item: *mut Json) -> bool {
    let m: *mut Json = get(item, c"material".as_ptr().cast_mut());
    let image0: *mut Json = get(item, c"image".as_ptr().cast_mut());
    if strncmp(id(m), c"user:".as_ptr().cast_mut(), 5usize) != 0
        || (*id(m).offset(5isize)) == 0
        || strlen(id(m)) > 240usize
        || count(get(catalog, c"customMaterials".as_ptr().cast_mut())) >= 2048
        || !find_id(get(catalog, c"customMaterials".as_ptr().cast_mut()), id(m)).is_null()
    {
        return false;
    }
    let texture: *mut i8 = text(m, c"texture".as_ptr().cast_mut());
    if strncmp(texture, c"asset:".as_ptr().cast_mut(), 6usize) == 0 {
        if (*id(image0)) == 0
            || strlen(id(image0)) > 240usize
            || !(strcmp(id(image0), texture.offset(6isize)) == 0)
        {
            return false;
        }
        let mut w: i32 = 0;
        let mut h: i32 = 0;
        let mut pixels: *mut u32 = null_mut::<u32>();
        if !decode_picture(image0, 32, &raw mut pixels, &raw mut w, &raw mut h) {
            return false;
        }
        free(pixels as *mut c_void);
        let added: *mut Json = transfer_texture(catalog, image0, true);
        if added.is_null() {
            return false;
        }
        let mut ref_: [i8; 256] = [0; 256];
        snprintf(
            &raw mut ref_ as *mut i8,
            size_of::<[i8; 256]>(),
            c"asset:%s".as_ptr().cast_mut(),
            id(added),
        );
        setstr(m, c"texture".as_ptr().cast_mut(), &raw mut ref_ as *mut i8);
    }
    return (save_material(catalog, m) != (null_mut::<c_void>() as *mut Json));
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ImportData {
    pub settings: *mut Json,
    pub templates: *mut Json,
    pub catalog: *mut Json,
    pub plans: i32,
    pub defaults: i32,
    pub finishes: i32,
    pub skipped: i32,
}
unsafe fn prepare_import(data: *mut Json) -> ImportData {
    let mut result: ImportData = ImportData {
        settings: profile_preferences(data),
        templates: copy(app.templates),
        catalog: copy(app.catalog),
        ..zeroed()
    };
    let items: *mut Json = ensure(result.templates, c"items".as_ptr().cast_mut(), ARRAY);
    {
        let mut j: i32 = 0;
        while j < 2 {
            {
                let list: *mut Json = get(
                    data,
                    if j != 0 {
                        c"templates".as_ptr().cast_mut()
                    } else {
                        c"idb:templates".as_ptr().cast_mut()
                    },
                );
                {
                    let mut i: i32 = 0;
                    while i < count(list) {
                        {
                            if !items.is_null() && (add_template(items, at(list, i)) as i32) != 0 {
                                result.plans += 1;
                            } else {
                                result.skipped += 1;
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    result.defaults = add_defaults(
        result.templates,
        get(data, c"my-defaults".as_ptr().cast_mut()),
    );
    let materials: *mut Json = get(data, c"user-materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(materials) {
            {
                if (i < 2048 && (add_material(result.catalog, at(materials, i)) as i32) != 0) {
                    result.finishes += 1;
                } else {
                    result.skipped += 1;
                }
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn save_import(
    path: *mut u16,
    dest: *mut *mut Json,
    next: *mut *mut Json,
    limit: usize,
) -> bool {
    if (*path) == 0 || !save_bounded_json(path, *next, limit) {
        return false;
    }
    drop(*dest);
    (*dest) = *next;
    (*next) = null_mut::<Json>();
    return true;
}

unsafe fn accept_import(data: *mut ImportData, options: *mut Json) {
    let mut failed: u32 = 0u32;
    let mut settings0: i32 = 0;
    let mut plans: i32 = 0;
    let mut defaults: i32 = 0;
    let mut materials: i32 = 0;
    if (flag(options, c"library".as_ptr().cast_mut()) as i32) != 0
        && ((*data).plans != 0 || (*data).defaults != 0)
    {
        if save_import(
            &raw mut app.templates_path as *mut u16,
            &raw mut app.templates,
            &raw mut (*data).templates,
            (32u32 * 1024u32 * 1024u32) as usize,
        ) {
            plans = (*data).plans;
            defaults = (*data).defaults;
        } else {
            failed |= 1u32;
        }
    }
    if (flag(options, c"materials".as_ptr().cast_mut()) as i32) != 0 && (*data).finishes != 0 {
        if save_import(
            &raw mut app.catalog_path as *mut u16,
            &raw mut app.catalog,
            &raw mut (*data).catalog,
            (16 * PROFILE_MB) as usize,
        ) {
            materials = (*data).finishes;
        } else {
            failed |= 2u32;
        }
    }
    if flag(options, c"preferences".as_ptr().cast_mut()) {
        let mut next: *mut Json = copy(app.prefs);
        let n: i32 = preference_changes(
            next,
            (*data).settings,
            flag(options, c"replace".as_ptr().cast_mut()),
        );
        if n != 0
            && (save_import(
                &raw mut app.preferences_path as *mut u16,
                &raw mut app.prefs,
                &raw mut next,
                PROFILE_MB as usize,
            ) as i32)
                != 0
        {
            settings0 = n;
        } else if n != 0 {
            failed |= 4u32;
        }
        drop(next);
    }
    if materials != 0 || settings0 != 0 || plans != 0 || defaults != 0 {
        migrate_templates();
        preferences_apply();
        theme_update();
        app.rebuild = true;
        preview_stop();
        arrange_windows();
        {
            let mut i: i32 = 0;
            while i < PANEL_COUNT {
                browser_refresh(i, true);
                i += 1;
            }
        }
        view_refresh();
        update_ui();
        redraw();
    }
    let mut summary: [u16; 512] = [0; 512];
    swprintf(  &raw mut summary  as *mut u16 , (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Templates added    %d\nDefault sets added    %d\nMaterials added    %d\nPreferences updated    %d%ls%ls%ls%ls"), plans, defaults, materials, settings0,  if  failed != 0  { wide_ptr!("\n\nCheck the file location and size limit for each list that could not be saved.") } else { wide_ptr!("") } ,  if  (failed &  1u32 ) != 0  { wide_ptr!("\nTemplates and defaults were left unchanged (32 MB limit).") } else { wide_ptr!("") } ,  if  (failed &  2u32 ) != 0  { wide_ptr!("\nThe material catalog was left unchanged (16 MB limit).") } else { wide_ptr!("") } ,  if  (failed &  4u32 ) != 0  { wide_ptr!("\nPreferences were left unchanged (1 MB limit).") } else { wide_ptr!("") } );
    native_prompt(
        app.main,
        &raw mut summary as *mut u16,
        wide_ptr!("Import Earlier Data"),
        (0 | (if failed != 0 { 48 } else { 64 })) as u32,
    );
}

unsafe fn review_import(data: *mut ImportData, name: *mut i8, partial: bool) {
    let options: *mut Json = node(OBJECT);
    setbool(
        options,
        c"preferences".as_ptr().cast_mut(),
        count((*data).settings) > 0,
    );
    setbool(
        options,
        c"library".as_ptr().cast_mut(),
        (*data).plans + (*data).defaults > 0,
    );
    setbool(
        options,
        c"materials".as_ptr().cast_mut(),
        (*data).finishes > 0,
    );
    let mut summary: [i8; 180] = [0; 180];
    let mut skipped: [i8; 120] = [0; 120];
    snprintf(
        &raw mut summary as *mut i8,
        size_of::<[i8; 180]>(),
        c"Templates %d   Defaults %d   Materials %d   Preferences %d"
            .as_ptr()
            .cast_mut(),
        (*data).plans,
        (*data).defaults,
        (*data).finishes,
        count((*data).settings),
    );
    snprintf(
        &raw mut skipped as *mut i8,
        size_of::<[i8; 120]>(),
        c"Duplicates or unsupported items skipped    %d"
            .as_ptr()
            .cast_mut(),
        (*data).skipped,
    );
    let mut choices: [Setting; 8] = [
        Setting {
            page: wide_ptr!("Import"),
            path: c"_profile".as_ptr().cast_mut(),
            label: wide_ptr!("Earlier profile"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: name,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Available"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut summary as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"library".as_ptr().cast_mut(),
            label: wide_ptr!("Add templates and defaults"),
            type_: if (*data).plans != 0 || (*data).defaults != 0 {
                CHECK_BOX
            } else {
                READ_FIELD
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"None to add".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"materials".as_ptr().cast_mut(),
            label: wide_ptr!("Add user materials"),
            type_: if (*data).finishes != 0 {
                CHECK_BOX
            } else {
                READ_FIELD
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"None to add".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"preferences".as_ptr().cast_mut(),
            label: wide_ptr!("Import preferences"),
            type_: if count((*data).settings) != 0 {
                CHECK_BOX
            } else {
                READ_FIELD
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"None to add".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"replace".as_ptr().cast_mut(),
            label: wide_ptr!("Replace existing preferences"),
            type_: if count((*data).settings) != 0 {
                CHECK_BOX
            } else {
                READ_FIELD
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"No".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_info".as_ptr().cast_mut(),
            label: wide_ptr!("Review"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut skipped as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_warning".as_ptr().cast_mut(),
            label: wide_ptr!("Partial import"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Some data could not be read. Close the old editor before retrying."
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Import Earlier Data"),
        target: options,
        fields: &raw mut choices as *mut Setting,
        count: (((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32)
            - (if (partial as i32) != 0 { 0 } else { 1 })),
        owner: app.main,
        ..zeroed()
    };
    ui .help = wide_ptr!("Bring in data from an earlier version of Open Architect. Import adds missing entries. Replace existing preferences lets earlier values take precedence. File history, recovery and undo settings stay unchanged. The earlier profile is read only.");
    if (inspect_settings(&raw mut ui) as i32) != 0
        && ((flag(options, c"preferences".as_ptr().cast_mut()) as i32) != 0
            || (flag(options, c"materials".as_ptr().cast_mut()) as i32) != 0
            || (flag(options, c"library".as_ptr().cast_mut()) as i32) != 0)
    {
        accept_import(data, options);
    }
    drop(options);
}

#[no_mangle]
pub unsafe extern "C" fn import_profile() {
    static mut names: [*mut u16; 2] = unsafe {
        [
            wide_ptr!("Open 3D House Designer"),
            wide_ptr!("Open Architect"),
        ]
    };
    static mut labels: [*mut i8; 2] = unsafe {
        [
            c"Open 3D House Designer".as_ptr().cast_mut(),
            c"Open Architect".as_ptr().cast_mut(),
        ]
    };
    let mut profile: [u16; 1024] = [0; 1024];
    let mut check: [u16; 1024] = [0; 1024];
    let mut found: [i32; 2] = [0; 2];
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut u16; 2]>() / size_of::<*mut u16>()) as i32)) {
            if (profile_folder(
                &raw mut profile as *mut u16,
                &raw mut app.roaming as *mut u16,
                *(&raw mut names as *mut *mut u16).offset(i as isize),
            ) as i32)
                != 0
                && ((profile_folder(
                    &raw mut check as *mut u16,
                    &raw mut profile as *mut u16,
                    wide_ptr!("Local Storage"),
                ) as i32)
                    != 0
                    || (profile_folder(
                        &raw mut check as *mut u16,
                        &raw mut profile as *mut u16,
                        wide_ptr!("IndexedDB"),
                    ) as i32)
                        != 0)
            {
                (*(&raw mut found as *mut i32).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = i;
            }
            i += 1;
        }
    }
    if n == 0 {
        notice(wide_ptr!(
            "No earlier Open Architect profile was found for this Windows account."
        ));
        return;
    }
    let mut pick: i32 = 0;
    if n > 1 {
        let rows: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < n {
                list_row(
                    rows,
                    *(&raw mut labels as *mut *mut i8)
                        .offset(*(&raw mut found as *mut i32).offset(i as isize) as isize),
                    null_mut::<i8>(),
                );
                i += 1;
            }
        }
        pick = choose_item(
            app.main,
            wide_ptr!("Earlier Open Architect Profiles"),
            rows,
            0,
            wide_ptr!("Review"),
        );
        drop(rows);
    }
    if (pick < 0
        || pick >= n
        || !profile_folder(
            &raw mut profile as *mut u16,
            &raw mut app.roaming as *mut u16,
            *(&raw mut names as *mut *mut u16)
                .offset(*(&raw mut found as *mut i32).offset(pick as isize) as isize),
        ))
    {
        return;
    }
    let before: *mut c_void = SetCursor(LoadCursorW(
        null_mut::<c_void>(),
        (32514u16 as u64) as *mut u16,
    ));
    let mut partial: bool = false;
    let raw: *mut Json = read_earlier_profile(&raw mut profile as *mut u16, &raw mut partial);
    let mut data: ImportData = prepare_import(raw);
    drop(raw);
    SetCursor(before);
    if count(data.settings) == 0 && data.plans == 0 && data.finishes == 0 && data.defaults == 0 {
        if partial {
            notice(wide_ptr!(
                "The earlier profile could not be read. Close the old editor and try again."
            ));
        } else {
            notice(wide_ptr!(
                "No new templates, materials, defaults or preferences were found."
            ));
        }
    } else {
        review_import(
            &raw mut data,
            *(&raw mut labels as *mut *mut i8)
                .offset(*(&raw mut found as *mut i32).offset(pick as isize) as isize),
            partial,
        );
    }
    drop(data.settings);
    drop(data.templates);
    drop(data.catalog);
}
