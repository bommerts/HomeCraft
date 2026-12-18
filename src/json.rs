//! The editable plan tree. Preserve field order, number spellings and byte
//! offsets so undo, file saves and imports use the same representation.
//!
//! The desktop and its test harness pass nodes and text across the native ABI.
//! Each mutable node owns its children, key and value through the Windows CRT.
//! A compiled catalog instead owns a single read-only arena at the root.

use super::{Json, ARRAY, J_BOOL, NIL, NUMBER, OBJECT, STRING};
use std::borrow::Cow;
use std::ffi::{c_void, CStr};
use std::ptr::{self, null_mut};

type Tree = *mut Json;
type Text = *mut i8;
const BYTE_LIMIT: usize = 32 * 1024 * 1024;
const VALUE_LIMIT: usize = 1_000_000;
const DEPTH_LIMIT: usize = 96;
const MEMBER_LIMIT: usize = 16_384;
const SMALL_OBJECT: usize = 24;
const NO_SUPPLIER: &[u8] = br#""\u0000none""#;

extern "C" {
    fn realloc(p: *mut c_void, bytes: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn strcmp(a: *const i8, b: *const i8) -> i32;
    fn strtod(s: *const i8, end: *mut *mut i8) -> f64;
    fn __stdio_common_vsprintf(
        options: u64,
        buffer: Text,
        capacity: usize,
        format: *const i8,
        locale: *mut c_void,
        args: *const i8,
    ) -> i32;
}

#[no_mangle]
pub unsafe extern "C" fn resize(p: *mut c_void, n: usize) -> *mut c_void {
    let result = realloc(p, n.max(1));
    if result.is_null() {
        std::process::abort();
    }
    result
}

unsafe fn own_bytes(bytes: &[u8]) -> Text {
    let p = resize(null_mut(), bytes.len() + 1).cast::<u8>();
    ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    *p.add(bytes.len()) = 0;
    p.cast()
}

unsafe fn duplicate(s: Text) -> Text {
    if s.is_null() {
        null_mut()
    } else {
        own_bytes(CStr::from_ptr(s).to_bytes())
    }
}

#[no_mangle]
pub unsafe extern "C" fn node(kind: i32) -> Tree {
    let j = resize(null_mut(), size_of::<Json>()).cast::<Json>();
    j.write(Json {
        key: null_mut(),
        value: null_mut(),
        number: 0.0,
        kind,
        n: 0,
        cap: 0,
        child: null_mut(),
    });
    j
}

#[no_mangle]
pub unsafe extern "C" fn drop(j: Tree) {
    if j.is_null() {
        return;
    }
    if (*j).cap < 0 {
        if (*j).cap == i32::MIN {
            super::files::drop_catalog(j);
        }
        return;
    }
    if !(*j).child.is_null() {
        for i in 0..(*j).n {
            drop(*(*j).child.add(i as usize));
        }
        free((*j).child.cast());
    }
    if !(*j).value.is_null() {
        free((*j).value.cast());
    }
    if !(*j).key.is_null() {
        free((*j).key.cast());
    }
    free(j.cast());
}

#[no_mangle]
pub unsafe extern "C" fn push(a: Tree, c: Tree) -> Tree {
    if !c.is_null() && (*c).cap < 0 {
        return null_mut();
    }
    if a.is_null()
        || c.is_null()
        || ((*a).kind != ARRAY && ((*a).kind != OBJECT || (*c).key.is_null()))
        || (*a).n < 0
        || (*a).n > (*a).cap
        || (*a).n > i32::MAX / 2
    {
        drop(c);
        return null_mut();
    }
    if (*a).n == (*a).cap {
        (*a).cap = (2 * (*a).cap).max(4);
        (*a).child = resize((*a).child.cast(), (*a).cap as usize * size_of::<Tree>()).cast();
    }
    *(*a).child.add((*a).n as usize) = c;
    (*a).n += 1;
    c
}

#[no_mangle]
pub unsafe extern "C" fn copy(j: Tree) -> Tree {
    if j.is_null() {
        return null_mut();
    }
    let c = node((*j).kind);
    (*c).number = (*j).number;
    (*c).key = duplicate((*j).key);
    (*c).value = duplicate((*j).value);
    if (*j).n > 0 {
        // The source count is known, so copy directly to a single allocation.
        let n = (*j).n as usize;
        let children = resize(null_mut(), n * size_of::<Tree>()).cast::<Tree>();
        for i in 0..n {
            children.add(i).write(copy(*(*j).child.add(i)));
        }
        (*c).child = children;
        (*c).n = (*j).n;
        (*c).cap = (*j).n;
    }
    c
}

#[inline]
unsafe fn key_index(j: Tree, key: Text) -> Option<usize> {
    let first = *key;
    for i in 0..(*j).n {
        let c = *(*j).child.add(i as usize);
        if !c.is_null() {
            let name = (*c).key;
            if !name.is_null() && *name == first && strcmp(name, key) == 0 {
                return Some(i as usize);
            }
        }
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn get(j: Tree, key: Text) -> Tree {
    if j.is_null() || (*j).kind != OBJECT || key.is_null() {
        return null_mut();
    }
    // Large catalog objects keep a second, sorted pointer list beside the
    // original list. Preserve the original order for browsing and encoding.
    if (*j).cap == -1 {
        let mut lo = 0;
        let mut hi = (*j).n as usize;
        let names = (*j).child.add(hi);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let item = *names.add(mid);
            match strcmp((*item).key, key).cmp(&0) {
                std::cmp::Ordering::Equal => return item,
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        return null_mut();
    }
    match key_index(j, key) {
        Some(i) => *(*j).child.add(i),
        None => null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn find_id(a: Tree, s: Text) -> Tree {
    if !a.is_null() && !s.is_null() {
        for i in 0..(*a).n {
            let item = *(*a).child.add(i as usize);
            let id = get(item, c"id".as_ptr().cast_mut());
            let name = if !id.is_null() && (*id).kind == STRING {
                (*id).value.cast_const()
            } else {
                c"".as_ptr()
            };
            if !name.is_null() && strcmp(name, s) == 0 {
                return item;
            }
        }
    }
    null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn put(j: Tree, key: Text, c: Tree) -> Tree {
    if !c.is_null() && (*c).cap < 0 {
        return null_mut();
    }
    if j.is_null() || (*j).kind != OBJECT || key.is_null() || c.is_null() || (*j).cap < 0 {
        drop(c);
        return null_mut();
    }
    let index = key_index(j, key);
    // The caller may pass the current key or a pointer into the old value.
    let name = duplicate(key);
    free((*c).key.cast());
    (*c).key = name;
    if let Some(i) = index {
        let old = (*j).child.add(i).replace(c);
        if old != c {
            drop(old);
        }
        c
    } else {
        push(j, c)
    }
}

#[no_mangle]
pub unsafe extern "C" fn remove_at(a: Tree, i: i32) {
    if a.is_null() || i < 0 || i >= (*a).n || (*a).cap < 0 {
        return;
    }
    let slot = (*a).child.add(i as usize);
    if !(*slot).is_null() {
        drop(*slot);
        (*a).n -= 1;
        ptr::copy(slot.add(1), slot, ((*a).n - i) as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn unset(j: Tree, key: Text) {
    if !j.is_null() && (*j).kind == OBJECT && !key.is_null() {
        if let Some(i) = key_index(j, key) {
            remove_at(j, i as i32);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ensure(j: Tree, key: Text, kind: i32) -> Tree {
    let child = get(j, key);
    if child.is_null() || (*child).kind == NIL {
        put(j, key, node(kind))
    } else if (*child).kind == kind {
        child
    } else {
        null_mut()
    }
}

unsafe fn parent_at(mut parent: Tree, mut path: Text, create: bool) -> (Tree, Text) {
    if path.is_null() {
        return (null_mut(), null_mut());
    }
    while !parent.is_null() {
        let mut n = 0;
        while *path.add(n) != b'.' as i8 {
            if *path.add(n) == 0 {
                return (parent, path);
            }
            n += 1;
        }
        let mut key = [0i8; 128];
        if n == 0 || n >= key.len() {
            return (null_mut(), null_mut());
        }
        ptr::copy_nonoverlapping(path, key.as_mut_ptr(), n);
        path = path.add(n + 1);
        parent = if create {
            ensure(parent, key.as_mut_ptr(), OBJECT)
        } else {
            get(parent, key.as_mut_ptr())
        };
    }
    (parent, path)
}

#[no_mangle]
pub unsafe extern "C" fn property(root: Tree, path: Text) -> Tree {
    let (parent, name) = parent_at(root, path, false);
    get(parent, name)
}

#[no_mangle]
pub unsafe extern "C" fn assign_property(root: Tree, path: Text, value: Tree) -> bool {
    let (parent, name) = parent_at(root, path, true);
    if value.is_null() {
        unset(parent, name);
        !parent.is_null()
    } else {
        !put(parent, name, value).is_null()
    }
}

#[no_mangle]
pub unsafe extern "C" fn merge_fields(dst: Tree, src: Tree) {
    if dst.is_null()
        || src.is_null()
        || dst == src
        || (*dst).kind != OBJECT
        || (*src).kind != OBJECT
    {
        return;
    }
    for i in 0..(*src).n {
        let item = *(*src).child.add(i as usize);
        let old = get(dst, (*item).key);
        if !old.is_null() && (*old).kind == OBJECT && (*item).kind == OBJECT {
            merge_fields(old, item);
        } else {
            put(dst, (*item).key, copy(item));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn string_value(s: Text) -> Tree {
    let c = node(STRING);
    (*c).value = duplicate(s);
    c
}

fn whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t')
}

#[no_mangle]
pub unsafe extern "C" fn trim_field(j: Tree, key: Text) -> Text {
    let item = get(j, key);
    if item.is_null() || (*item).kind != STRING || (*item).value.is_null() {
        return c"".as_ptr().cast_mut();
    }
    let s = (*item).value;
    if (*item).cap < 0 {
        return s;
    }
    let bytes = CStr::from_ptr(s).to_bytes();
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && whitespace(bytes[start]) {
        start += 1;
    }
    while end > start && whitespace(bytes[end - 1]) {
        end -= 1;
    }
    if start != 0 {
        ptr::copy(s.add(start), s, end - start);
    }
    *s.add(end - start) = 0;
    s
}

#[no_mangle]
pub unsafe extern "C" fn setstr(j: Tree, key: Text, s: Text) {
    put(j, key, string_value(s));
}

#[no_mangle]
pub unsafe extern "C" fn setnum(j: Tree, key: Text, x: f64) {
    let c = node(NUMBER);
    (*c).number = x;
    put(j, key, c);
}

#[no_mangle]
pub unsafe extern "C" fn update_number(value: Tree, x: f64) {
    if !value.is_null() && (*value).cap >= 0 && (*value).kind == NUMBER && (*value).number != x {
        // An edited coordinate must no longer serialize its original spelling.
        free((*value).value.cast());
        (*value).value = null_mut();
        (*value).number = x;
    }
}

#[no_mangle]
pub unsafe extern "C" fn push_number(a: Tree, x: f64) {
    if !a.is_null() && (*a).kind == ARRAY {
        let c = node(NUMBER);
        (*c).number = x;
        push(a, c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn setbool(j: Tree, key: Text, b: bool) {
    let c = node(J_BOOL);
    (*c).number = u8::from(b) as f64;
    put(j, key, c);
}

#[no_mangle]
pub unsafe extern "C" fn number(j: Tree, key: Text, fallback: f64) -> f64 {
    let c = get(j, key);
    if !c.is_null() && (*c).kind == NUMBER {
        (*c).number
    } else {
        fallback
    }
}

// Hold ownership while decoding. A malformed field releases its whole partial
// subtree, even if decoding fails several objects further down.
struct Owned(Tree);

impl Owned {
    fn new(kind: i32) -> Self {
        Self(unsafe { node(kind) })
    }

    fn into_raw(self) -> Tree {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { drop(self.0) }
    }
}

struct Reader<'a> {
    rest: &'a [u8],
    remaining: usize,
}

impl<'a> Reader<'a> {
    fn consume(&mut self, b: u8) -> bool {
        if self.rest.first() != Some(&b) {
            return false;
        }
        self.rest = &self.rest[1..];
        true
    }

    fn skip_space(&mut self) {
        while self.rest.first().is_some_and(|&b| whitespace(b)) {
            self.rest = &self.rest[1..];
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut code = 0;
        for &b in self.rest.get(..4)? {
            code = code * 16 + (b as char).to_digit(16)?;
        }
        self.rest = &self.rest[4..];
        Some(code)
    }

    fn escape(&mut self, bytes: &mut Vec<u8>) -> Option<()> {
        let (&code, rest) = self.rest.split_first()?;
        self.rest = rest;
        let byte = match code {
            b'"' | b'\\' | b'/' => code,
            b'b' => 8,
            b'f' => 12,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                let mut value = self.hex4()?;
                if (0xd800..0xdc00).contains(&value) {
                    self.rest = self.rest.strip_prefix(br"\u")?;
                    let low = self.hex4()?;
                    if !(0xdc00..0xe000).contains(&low) {
                        return None;
                    }
                    value = 0x10000 + ((value - 0xd800) << 10) + (low - 0xdc00);
                }
                // Text crossing the desktop ABI cannot contain an internal NUL.
                if value == 0 {
                    return None;
                }
                let ch = char::from_u32(value)?;
                bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                return Some(());
            }
            _ => return None,
        };
        bytes.push(byte);
        Some(())
    }

    fn string(&mut self) -> Option<Cow<'a, [u8]>> {
        if !self.consume(b'"') {
            return None;
        }
        // The input passed UTF-8 validation on entry. Only escapes need a
        // temporary buffer. Most keys and values borrow directly from the file.
        let mut decoded = Vec::new();
        loop {
            let end = self
                .rest
                .iter()
                .position(|&b| b < 32 || b == b'"' || b == b'\\')?;
            let (plain, tail) = self.rest.split_at(end);
            self.rest = &tail[1..];
            if tail[0] == b'"' && decoded.is_empty() {
                return Some(Cow::Borrowed(plain));
            }
            decoded.extend_from_slice(plain);
            match tail[0] {
                b'"' => return Some(Cow::Owned(decoded)),
                b'\\' => self.escape(&mut decoded)?,
                _ => return None,
            }
        }
    }

    fn digits(&mut self) -> Option<()> {
        let before = self.rest.len();
        while self.rest.first().is_some_and(u8::is_ascii_digit) {
            self.rest = &self.rest[1..];
        }
        (before != self.rest.len()).then_some(())
    }

    fn number(&mut self) -> Option<Owned> {
        let start = self.rest;
        self.consume(b'-');
        if !self.consume(b'0') {
            self.digits()?;
        }
        if self.consume(b'.') {
            self.digits()?;
        }
        if self.consume(b'e') || self.consume(b'E') {
            if !self.consume(b'+') {
                self.consume(b'-');
            }
            self.digits()?;
        }
        let len = start.len() - self.rest.len();
        if len > 128 {
            return None;
        }
        let result = Owned::new(NUMBER);
        unsafe {
            let j = &mut *result.0;
            j.value = own_bytes(&start[..len]);
            j.number = strtod(j.value, null_mut());
            if !j.number.is_finite() {
                return None;
            }
        }
        Some(result)
    }

    fn container(&mut self, depth: usize, object: bool) -> Option<Owned> {
        self.rest = &self.rest[1..];
        let result = Owned::new(if object { OBJECT } else { ARRAY });
        let end = if object { b'}' } else { b']' };
        self.skip_space();
        if self.consume(end) {
            return Some(result);
        }
        loop {
            let key = if object {
                if unsafe { (*result.0).n as usize } >= MEMBER_LIMIT {
                    return None;
                }
                self.skip_space();
                let name = self.string()?;
                self.skip_space();
                if !self.consume(b':') {
                    return None;
                }
                Some(name)
            } else {
                None
            };
            let child = self.value(depth + 1, key.as_deref() == Some(b"supplier"))?;
            unsafe {
                if let Some(name) = key {
                    let s = own_bytes(&name);
                    (*child.0).key = s;
                    if ((*result.0).n as usize) < SMALL_OBJECT && key_index(result.0, s).is_some() {
                        return None;
                    }
                }
                push(result.0, child.into_raw());
            }
            self.skip_space();
            if self.consume(end) {
                break;
            }
            if !self.consume(b',') {
                return None;
            }
        }
        // Sort a temporary list only for large objects, keeping the original
        // member order intact for history and round trips.
        if object && unsafe { (*result.0).n as usize } > SMALL_OBJECT {
            unsafe {
                let children =
                    std::slice::from_raw_parts((*result.0).child, (*result.0).n as usize);
                let mut names: Vec<_> = children.iter().map(|&child| (*child).key).collect();
                names.sort_unstable_by(|&a, &b| strcmp(a, b).cmp(&0));
                if names.windows(2).any(|pair| strcmp(pair[0], pair[1]) == 0) {
                    return None;
                }
            }
        }
        Some(result)
    }

    fn value(&mut self, depth: usize, supplier: bool) -> Option<Owned> {
        if depth > DEPTH_LIMIT || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        self.skip_space();
        match self.rest.first()? {
            b'{' => self.container(depth, true),
            b'[' => self.container(depth, false),
            b'"' => {
                // This entire token, in the supplier field only, means
                // "unassigned" in the original materials list format.
                let s = if supplier && self.rest.starts_with(NO_SUPPLIER) {
                    self.rest = &self.rest[NO_SUPPLIER.len()..];
                    Cow::Borrowed(&b"#none"[..])
                } else {
                    self.string()?
                };
                let result = Owned::new(STRING);
                unsafe { (*result.0).value = own_bytes(&s) };
                Some(result)
            }
            b'-' | b'0'..=b'9' => self.number(),
            b't' => {
                self.rest = self.rest.strip_prefix(b"true")?;
                let result = Owned::new(J_BOOL);
                unsafe { (*result.0).number = 1.0 };
                Some(result)
            }
            b'f' => {
                self.rest = self.rest.strip_prefix(b"false")?;
                Some(Owned::new(J_BOOL))
            }
            b'n' => {
                self.rest = self.rest.strip_prefix(b"null")?;
                Some(Owned::new(NIL))
            }
            _ => None,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn parse(s: Text, len: usize) -> Tree {
    if s.is_null() || len > BYTE_LIMIT {
        return null_mut();
    }
    let bytes = std::slice::from_raw_parts(s.cast::<u8>(), len);
    if std::str::from_utf8(bytes).is_err() {
        return null_mut();
    }
    let mut reader = Reader {
        rest: bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
        remaining: VALUE_LIMIT,
    };
    let Some(result) = reader.value(0, false) else {
        return null_mut();
    };
    reader.skip_space();
    if reader.rest.is_empty() {
        result.into_raw()
    } else {
        null_mut()
    }
}

// Write straight to a CRT buffer so callers can free it without a copy.
#[derive(Default)]
struct Writer {
    data: *mut u8,
    len: usize,
    capacity: usize,
    values: usize,
}

impl Drop for Writer {
    fn drop(&mut self) {
        unsafe { free(self.data.cast()) };
    }
}

impl Writer {
    #[cold]
    fn grow(&mut self, n: usize) -> Option<()> {
        if n > BYTE_LIMIT - self.len {
            return None;
        }
        let need = self.len + n + 1;
        self.capacity = (need + need / 2 + 16).min(BYTE_LIMIT + 1);
        self.data = unsafe { resize(self.data.cast(), self.capacity).cast() };
        Some(())
    }

    #[inline]
    fn append(&mut self, bytes: &[u8]) -> Option<()> {
        if bytes.len() >= self.capacity - self.len {
            self.grow(bytes.len())?;
        }
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), self.data.add(self.len), bytes.len());
        }
        self.len += bytes.len();
        Some(())
    }

    unsafe fn quote(&mut self, s: Text) -> Option<()> {
        if s.is_null() {
            return None;
        }
        let bytes = CStr::from_ptr(s).to_bytes();
        self.append(b"\"")?;
        let mut start = 0;
        let mut non_ascii = false;
        for (i, &b) in bytes.iter().enumerate() {
            non_ascii |= b >= 128;
            if b >= 32 && b != b'"' && b != b'\\' {
                continue;
            }
            self.append(&bytes[start..i])?;
            if b < 32 {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                self.append(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    HEX[(b >> 4) as usize],
                    HEX[(b & 15) as usize],
                ])?;
            } else {
                self.append(&[b'\\', b])?;
            }
            start = i + 1;
        }
        if non_ascii {
            std::str::from_utf8(bytes).ok()?;
        }
        self.append(&bytes[start..])?;
        self.append(b"\"")
    }

    unsafe fn number(&mut self, j: &Json) -> Option<()> {
        let x = j.number;
        if !x.is_finite() {
            return None;
        }
        if !j.value.is_null() {
            return self.append(CStr::from_ptr(j.value).to_bytes());
        }
        // Most freshly authored numbers are integer coordinates and counters.
        // This path also canonicalizes negative zero without a separate edit.
        let mut buffer = [0u8; 48];
        let integer = x as i32;
        if integer as f64 == x {
            let mut i = buffer.len();
            let mut n = integer.unsigned_abs();
            loop {
                i -= 1;
                buffer[i] = b'0' + (n % 10) as u8;
                n /= 10;
                if n == 0 {
                    break;
                }
            }
            if integer < 0 {
                i -= 1;
                buffer[i] = b'-';
            }
            return self.append(&buffer[i..]);
        }
        // Match the Windows CRT's exact %.17g rounding and exponent spelling.
        // The only argument in a Windows x64 va_list is one 8-byte double.
        const STANDARD_SNPRINTF: u64 = 1 << 1;
        const STANDARD_ROUNDING: u64 = 1 << 5;
        let n = __stdio_common_vsprintf(
            STANDARD_SNPRINTF | STANDARD_ROUNDING,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            c"%.17g".as_ptr(),
            null_mut(),
            ptr::from_ref(&x).cast(),
        );
        self.append(buffer.get(..n as usize)?)
    }

    unsafe fn emit(&mut self, j: Tree, offsets: *mut usize, depth: usize) -> Option<()> {
        if depth > DEPTH_LIMIT || self.values == VALUE_LIMIT {
            return None;
        }
        self.values += 1;
        let item = j.as_ref()?;
        match item.kind {
            OBJECT | ARRAY => {
                let object = item.kind == OBJECT;
                if item.n < 0 || (object && item.n as usize > MEMBER_LIMIT) {
                    return None;
                }
                self.append(if object { b"{" } else { b"[" })?;
                for i in 0..item.n as usize {
                    let c = *item.child.add(i);
                    if i != 0 {
                        self.append(b",")?;
                    }
                    if !offsets.is_null() {
                        *offsets.add(i) = self.len;
                    }
                    if object {
                        self.quote(c.as_ref()?.key)?;
                        self.append(b":")?;
                    }
                    self.emit(c, null_mut(), depth + 1)?;
                }
                self.append(if object { b"}" } else { b"]" })?;
                if !offsets.is_null() {
                    *offsets.add(item.n as usize) = self.len;
                }
                Some(())
            }
            STRING => {
                if !item.key.is_null()
                    && !item.value.is_null()
                    && strcmp(item.key, c"supplier".as_ptr()) == 0
                    && strcmp(item.value, c"#none".as_ptr()) == 0
                {
                    self.append(NO_SUPPLIER)
                } else {
                    self.quote(item.value)
                }
            }
            NUMBER => self.number(item),
            J_BOOL => self.append(if item.number != 0.0 {
                b"true"
            } else {
                b"false"
            }),
            _ => self.append(b"null"),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn encode(j: Tree) -> Text {
    encode_fields(j, null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn encode_fields(j: Tree, offsets: *mut usize) -> Text {
    let mut out = Writer::default();
    if out.emit(j, offsets, 0).is_none() {
        return null_mut();
    }
    *out.data.add(out.len) = 0;
    std::mem::ManuallyDrop::new(out).data.cast()
}

fn mix(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    h
}

/// Hash native values directly so redraw checks need no encoded copy.
#[no_mangle]
pub unsafe extern "C" fn json_stamp(seed: u64, j: Tree) -> u64 {
    let mut h = if seed == 0 {
        14695981039346656037
    } else {
        seed
    };
    let Some(item) = j.as_ref() else {
        return mix(h, b"?");
    };
    if !item.key.is_null() {
        h = mix(h, CStr::from_ptr(item.key).to_bytes_with_nul());
    }
    h = mix(h, &item.kind.to_ne_bytes());
    match item.kind {
        NUMBER | J_BOOL => mix(h, &item.number.to_ne_bytes()),
        STRING if !item.value.is_null() => mix(h, CStr::from_ptr(item.value).to_bytes_with_nul()),
        _ => {
            h = mix(h, &item.n.to_ne_bytes());
            for i in 0..item.n {
                h = json_stamp(h, *item.child.add(i as usize));
            }
            h
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_original_precision_and_round_edits_like_windows() {
        unsafe {
            let input = br#"[9007199254740993,0,-0]"#;
            let root = Owned(parse(input.as_ptr().cast_mut().cast(), input.len()));
            assert!(!root.0.is_null());
            let children = (*root.0).child;
            update_number(*children.add(1), 1807935514710988.25);
            let mut offsets = [0; 4];
            let result = encode_fields(root.0, offsets.as_mut_ptr());
            assert!(!result.is_null());
            let text = CStr::from_ptr(result).to_bytes();
            assert_eq!(text, b"[9007199254740993,1807935514710988.2,-0]");
            assert_eq!(offsets, [1, 18, 37, text.len()]);
            free(result.cast());
        }
    }

    #[test]
    fn indexed_catalog_preserves_original_order_and_edits_only_copies() {
        unsafe {
            let input = br#"{"c":3,"a":1,"b":2}"#;
            let root = Owned(parse(input.as_ptr().cast_mut().cast(), input.len()));
            assert!(!root.0.is_null());
            let j = root.0;
            let p = resize((*j).child.cast(), 6 * size_of::<Tree>()).cast::<Tree>();
            (*j).child = p;
            for (i, source) in [1, 2, 0].into_iter().enumerate() {
                p.add(3 + i).write(*p.add(source));
            }
            (*j).cap = -1;
            let name = c"a".as_ptr().cast_mut();
            assert_eq!(number(j, name, 0.0), 1.0);
            assert!(get(j, c"d".as_ptr().cast_mut()).is_null());
            let edit = Owned(copy(j));
            setnum(edit.0, name, 9.0);
            assert_eq!(number(edit.0, name, 0.0), 9.0);
            setnum(j, name, 9.0);
            let result = encode(j);
            assert!(!result.is_null());
            assert_eq!(CStr::from_ptr(result).to_bytes(), input);
            free(result.cast());
            (*j).cap = 6;
        }
    }
}
