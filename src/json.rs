//! The editable plan tree. Preserve field order, number spellings and byte
//! offsets so undo, file saves and imports use the same representation.
//!
//! The desktop and its test harness pass nodes and text across the native ABI.
//! Each mutable node owns its children, key and value through the Windows CRT.
//! A compiled catalog instead owns a single read-only arena at the root.
//!
//! Raw pointers are confined to four small types. `CrtVec` owns CRT memory,
//! `CText` borrows terminated text, `Node` borrows a tree and `Owned` is the
//! only owner of an editable tree. Foreign pointers enter through their unsafe
//! constructors, so parsing, encoding, lookups and hashing are safe code.

use super::{Json, ARRAY, J_BOOL, NIL, NUMBER, OBJECT, STRING};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::ffi::{c_void, CStr};
use std::io::Write;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ptr::{self, null_mut, NonNull};
use std::slice;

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
}

#[no_mangle]
pub unsafe extern "C" fn resize(p: *mut c_void, n: usize) -> *mut c_void {
    let result = realloc(p, n.max(1));
    if result.is_null() {
        std::process::abort();
    }
    result
}

/// An array in CRT memory. Callers across the ABI can free the result or keep
/// growing it, which the Rust allocator would not allow.
///
/// `ptr` is null or a CRT allocation with room for `capacity` items, of which
/// the first `len` are initialized.
struct CrtVec<T: Copy> {
    ptr: *mut T,
    len: usize,
    capacity: usize,
}

impl<T: Copy> CrtVec<T> {
    const fn new() -> Self {
        Self {
            ptr: null_mut(),
            len: 0,
            capacity: 0,
        }
    }

    fn with_capacity(capacity: usize) -> Self {
        let mut result = Self::new();
        if capacity != 0 {
            result.reallocate(capacity);
        }
        result
    }

    /// # Safety
    /// The caller transfers ownership of an array described by the invariant
    /// above, and must not use it again until `into_raw`.
    unsafe fn from_raw(ptr: *mut T, len: usize, capacity: usize) -> Self {
        Self { ptr, len, capacity }
    }

    /// The caller becomes responsible for freeing the array.
    fn into_raw(self) -> (*mut T, usize, usize) {
        let array = ManuallyDrop::new(self);
        (array.ptr, array.len, array.capacity)
    }

    fn reallocate(&mut self, capacity: usize) {
        const { assert!(align_of::<T>() <= 16, "Windows x64 malloc alignment") };
        assert!(capacity >= self.len);
        let bytes = capacity.checked_mul(size_of::<T>()).expect("array size");
        // SAFETY: We own `ptr`. `resize` aborts instead of returning null.
        self.ptr = unsafe { resize(self.ptr.cast(), bytes) }.cast();
        self.capacity = capacity;
    }

    #[inline]
    fn spare(&self) -> usize {
        self.capacity - self.len
    }

    #[inline]
    fn push(&mut self, item: T) {
        self.extend(&[item]);
    }

    /// Allocates exactly enough when full. Repeated callers reserve first.
    #[inline]
    fn extend(&mut self, items: &[T]) {
        if items.is_empty() {
            return;
        }
        if items.len() > self.spare() {
            self.reallocate(self.len.checked_add(items.len()).expect("array size"));
        }
        // SAFETY: There is room after `len`. An exclusive borrow of this array
        // means `items` cannot overlap it.
        unsafe { ptr::copy_nonoverlapping(items.as_ptr(), self.ptr.add(self.len), items.len()) };
        self.len += items.len();
    }
}

impl<T: Copy> Drop for CrtVec<T> {
    fn drop(&mut self) {
        // SAFETY: We own this allocation, and the CRT accepts null.
        unsafe { free(self.ptr.cast()) };
    }
}

/// Grow a native list without exposing uninitialized slots to Rust.
/// The capacity and count are limited to the signed fields in the ABI.
///
/// # Safety
/// The fields describe an exclusively owned CRT allocation with the
/// first count items initialized. They are independent of the allocation
/// and may be updated if its address changes.
pub(crate) unsafe fn crt_append<T: Copy>(
    ptr: &mut *mut T,
    count: &mut i32,
    capacity: &mut i32,
    item: T,
    initial: i32,
    limit: i32,
) -> bool {
    const {
        assert!(size_of::<T>() > 0);
    }
    if *count < 0
        || *capacity < *count
        || *count >= limit
        || initial < 1
        || (*capacity > 0 && ptr.is_null())
    {
        return false;
    }
    let grow = if *count == *capacity {
        if *capacity == 0 {
            initial.min(limit)
        } else {
            capacity.saturating_mul(2).min(limit)
        }
    } else {
        *capacity
    };
    if grow as usize > (isize::MAX as usize) / size_of::<T>() {
        return false;
    }
    // SAFETY: the caller transfers the array and all initialized slots
    // for the duration of this operation. Hand ownership straight back.
    let mut array = unsafe { CrtVec::from_raw(*ptr, *count as usize, *capacity as usize) };
    if grow > *capacity {
        array.reallocate(grow as usize)
    }
    array.push(item);
    let (next, len, cap) = array.into_raw();
    *ptr = next;
    *count = len as i32;
    *capacity = cap as i32;
    true
}

/// Convert into a caller-owned CRT array. Use this for ABIs that report
/// allocation failure to the caller. A partial conversion owns its buffer
/// until all elements have been initialized.
pub(crate) fn try_crt_map<T: Copy, U>(source: &[U], convert: impl Fn(&U) -> T) -> Option<*mut T> {
    const {
        assert!(size_of::<T>() > 0 && align_of::<T>() <= 16);
    }
    if source.is_empty() {
        return Some(null_mut());
    }
    let bytes = source
        .len()
        .checked_mul(size_of::<T>())
        .filter(|&n| n <= isize::MAX as usize)?;
    // SAFETY: realloc with a null address creates a fresh, aligned
    // allocation. No slots are exposed as initialized until push.
    let pointer = NonNull::new(unsafe { realloc(null_mut(), bytes) }.cast::<T>())?;
    let mut out = unsafe { CrtVec::from_raw(pointer.as_ptr(), 0, source.len()) };
    for item in source {
        out.push(convert(item));
    }
    Some(out.into_raw().0)
}

/// Copy initialized elements for a native owner who releases them with free.
/// Empty arrays are null. Never transfer a Rust Vec to the C allocator.
pub(crate) fn crt_copy<T: Copy>(items: &[T]) -> *mut T {
    crt_copy_with_capacity(items, items.len())
}

pub(crate) fn crt_copy_with_capacity<T: Copy>(items: &[T], capacity: usize) -> *mut T {
    const { assert!(size_of::<T>() > 0) };
    if items.is_empty() {
        return null_mut();
    }
    let mut out = CrtVec::with_capacity(capacity.max(items.len()));
    out.extend(items);
    out.into_raw().0
}

/// Copy text to a terminated CRT string. The caller owns the result.
fn own_bytes(bytes: &[u8]) -> Text {
    let mut text = CrtVec::with_capacity(bytes.len() + 1);
    text.extend(bytes);
    text.push(0);
    text.into_raw().0.cast()
}

/// Borrowed, terminated text. Unlike `&CStr` this is a single pointer, so a
/// lookup can reject most names by their first byte without measuring them.
#[derive(Clone, Copy)]
struct CText<'a>(NonNull<i8>, PhantomData<&'a CStr>);

impl<'a> CText<'a> {
    /// # Safety
    /// `s` must be null or NUL-terminated text, unchanged during `'a`.
    #[inline]
    unsafe fn from_raw(s: Text) -> Option<Self> {
        NonNull::new(s).map(|s| Self(s, PhantomData))
    }

    fn as_cstr(self) -> &'a CStr {
        // SAFETY: Both constructors guarantee terminated text for `'a`.
        unsafe { CStr::from_ptr(self.0.as_ptr()) }
    }

    fn bytes(self) -> &'a [u8] {
        self.as_cstr().to_bytes()
    }
}

impl<'a> From<&'a CStr> for CText<'a> {
    fn from(s: &'a CStr) -> Self {
        Self(NonNull::from(s).cast(), PhantomData)
    }
}

impl Ord for CText<'_> {
    /// Bytewise order, matching the sorted index of a compiled catalog.
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        // SAFETY: Both constructors guarantee terminated text.
        unsafe { strcmp(self.0.as_ptr(), other.0.as_ptr()) }.cmp(&0)
    }
}

impl PartialOrd for CText<'_> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for CText<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        // SAFETY: Terminated text always has a first byte.
        let same_start = unsafe { *self.0.as_ptr() == *other.0.as_ptr() };
        same_start && self.cmp(other).is_eq()
    }
}

impl Eq for CText<'_> {}

/// A borrowed tree, either editable or compiled. This keeps the original
/// pointer rather than a reference, since callers may edit through a result.
#[derive(Clone, Copy)]
struct Node<'a>(NonNull<Json>, PhantomData<&'a Json>);

impl<'a> Node<'a> {
    /// # Safety
    /// `j` must be null or a well-formed tree. Neither it nor anything below it
    /// may change while the result, or anything borrowed from it, is in use.
    #[inline]
    unsafe fn from_raw(j: Tree) -> Option<Self> {
        NonNull::new(j).map(|j| Self(j, PhantomData))
    }

    #[inline]
    fn item(self) -> &'a Json {
        // SAFETY: Guaranteed by `from_raw`.
        unsafe { self.0.as_ref() }
    }

    #[inline]
    fn kind(self) -> i32 {
        self.item().kind
    }

    /// Compiled nodes have a negative capacity and can never be edited.
    #[inline]
    fn compiled(self) -> bool {
        self.item().cap < 0
    }

    #[inline]
    fn key(self) -> Option<CText<'a>> {
        // SAFETY: A key is null or terminated text owned by this tree.
        unsafe { CText::from_raw(self.item().key) }
    }

    #[inline]
    fn value(self) -> Option<CText<'a>> {
        // SAFETY: A value is null or terminated text owned by this tree.
        unsafe { CText::from_raw(self.item().value) }
    }

    #[inline]
    fn slots(self) -> &'a [Tree] {
        let item = self.item();
        if item.n <= 0 {
            return &[];
        }
        // SAFETY: A well-formed node has `n` initialized child pointers.
        unsafe { slice::from_raw_parts(item.child, item.n as usize) }
    }

    /// The resource builder leaves an empty slot where it moves a child.
    #[inline]
    fn children(self) -> impl Iterator<Item = Option<Node<'a>>> {
        // SAFETY: Each slot is null or a well-formed child of this tree.
        self.slots()
            .iter()
            .map(|&child| unsafe { Node::from_raw(child) })
    }

    /// Large catalog objects keep a second, sorted pointer list beside the
    /// original list. Preserve the original order for browsing and encoding.
    #[inline]
    fn sorted(self) -> Option<&'a [Tree]> {
        let item = self.item();
        if item.cap != -1 {
            return None;
        }
        let n = item.n as usize;
        // SAFETY: A capacity of -1 marks exactly `n` further child pointers.
        Some(unsafe { slice::from_raw_parts(item.child.add(n), n) })
    }

    #[inline]
    fn position(self, name: CText) -> Option<usize> {
        self.children()
            .position(|child| child.and_then(Node::key) == Some(name))
    }

    #[inline]
    fn get(self, name: CText) -> Option<Node<'a>> {
        if self.kind() != OBJECT {
            return None;
        }
        if let Some(sorted) = self.sorted() {
            // SAFETY: The index holds the same children as the ordinary list.
            let node = |child: Tree| unsafe { Node::from_raw(child) };
            let i = sorted
                .binary_search_by(|&child| node(child).and_then(Node::key).cmp(&Some(name)))
                .ok()?;
            return node(sorted[i]);
        }
        self.children()
            .flatten()
            .find(|child| child.key() == Some(name))
    }

    /// The result is always editable, including copies of compiled templates.
    fn duplicate(self) -> Owned {
        self.copy_node(true)
    }

    fn copy_node(self, keep_key: bool) -> Owned {
        let item = self.item();
        let value = self.value().map(CText::bytes);
        let mut result = Owned::with_value(item.kind, item.number, value);
        if let Some(key) = self.key().filter(|_| keep_key) {
            result.set_key(key.bytes());
        }
        // The source count is known, so copy directly to a single allocation.
        let mut children = CrtVec::with_capacity(self.slots().len());
        for child in self.children() {
            children.push(child.map_or(null_mut(), |child| child.duplicate().into_raw()));
        }
        let (child, n, cap) = children.into_raw();
        // SAFETY: We own this new node. Its children are empty slots or new
        // trees, and their array is handed over here.
        let copy = unsafe { result.0.as_mut() };
        copy.child = child;
        copy.n = n as i32;
        copy.cap = cap as i32;
        result
    }

    /// Compare a value independently of the name its parent gave it.
    /// Nested keys, array order and the stored bits of numbers still matter.
    fn same_value(self, other: Self) -> bool {
        if self.0 == other.0 {
            return true;
        }
        let a = self.item();
        let b = other.item();
        if a.kind != b.kind {
            return false;
        }
        match a.kind {
            NUMBER | J_BOOL => a.number.to_bits() == b.number.to_bits(),
            STRING => self.value() == other.value(),
            _ => {
                a.n == b.n
                    && self
                        .children()
                        .zip(other.children())
                        .all(|pair| match pair {
                            (Some(left), Some(right)) => {
                                left.key() == right.key() && left.same_value(right)
                            }
                            (None, None) => true,
                            _ => false,
                        })
            }
        }
    }

    /// Hash native values directly so redraw checks need no encoded copy.
    fn stamp(self, mut h: u64) -> u64 {
        let item = self.item();
        if let Some(key) = self.key() {
            h = mix(h, key.as_cstr().to_bytes_with_nul());
        }
        h = mix(h, &item.kind.to_ne_bytes());
        match (item.kind, self.value()) {
            (NUMBER | J_BOOL, _) => mix(h, &item.number.to_ne_bytes()),
            (STRING, Some(value)) => mix(h, value.as_cstr().to_bytes_with_nul()),
            _ => {
                h = mix(h, &item.n.to_ne_bytes());
                self.children().fold(h, stamp)
            }
        }
    }
}

/// A read-only part of a plan. Missing fields propagate as empty views.
/// Neither keys nor values expose writable pointers to the calculation.
#[derive(Clone, Copy, Default)]
pub(crate) struct PlanRef<'a>(Option<Node<'a>>);

#[test]
fn field_view_requires_a_matching_key_and_leaves_both_owners_intact() {
    let drawing = Owned::from_bytes(br#"{"a":{"id":"a"},"b":{"id":"b"}}"#).unwrap();
    let other = Owned::from_bytes(br#"{"a":{"id":"new"},"c":1}"#).unwrap();
    let replacement = other.view().field(c"a").duplicate().unwrap();
    let old = drawing.view().stamp(0);
    let result = drawing.view().with_field(&replacement, |view| {
        assert!(view.field(c"b").same_node(drawing.view().field(c"b")));
        assert!(view.field(c"a").same_node(replacement.view()));
        view.field(c"a").id().to_owned()
    });
    assert_eq!(result.as_deref(), Some(c"new"));
    assert_eq!(drawing.view().stamp(0), old);
    assert_eq!(replacement.view().id(), c"new");
    assert!(drawing
        .view()
        .with_field(&other.view().field(c"c").duplicate().unwrap(), |_| ())
        .is_none());
    assert!(drawing
        .view()
        .with_field(&Owned::empty_object(), |_| ())
        .is_none());
}

impl<'a> PlanRef<'a> {
    pub(crate) const fn empty() -> Self {
        Self(None)
    }

    /// Snapshot the complete tree without borrowing storage from the source.
    pub(crate) fn duplicate(self) -> Option<Owned> {
        self.0.map(Node::duplicate)
    }

    /// Copy an object member into an array. Only the root loses its field
    /// name. Its children keep their keys, values and original order.
    pub(crate) fn copy_as_item(self) -> Option<Owned> {
        self.0.map(|node| node.copy_node(false))
    }

    /// # Safety
    /// The node must be null or point to a live tree which stays unchanged
    /// for the entire borrow, including any views derived from it.
    #[inline]
    pub(crate) unsafe fn from_raw(j: *mut Json) -> Self {
        Self(unsafe { Node::from_raw(j) })
    }

    #[inline]
    pub(crate) fn has(self, name: &CStr) -> bool {
        !self.field(name).is_null()
    }

    #[inline]
    pub(crate) fn field(self, name: &CStr) -> Self {
        Self(self.0.and_then(|node| node.get(name.into())))
    }

    /// Read one alternative value of a named object field. Both trees
    /// stay borrowed. Only the root slots are copied, so a report need
    /// not duplicate an entire drawing to try a few temporary room tags.
    /// The local root cannot be returned as a borrowed view.
    pub(crate) fn with_field<T>(
        self,
        replacement: &Owned,
        read: impl for<'view> FnOnce(PlanRef<'view>) -> T,
    ) -> Option<T> {
        let source = self.0.filter(|node| node.kind() == OBJECT)?;
        let index = source.position(replacement.view().key()?.into())?;
        let mut children = source.slots().to_vec();
        *children.get_mut(index)? = replacement.as_ptr().cast_mut();
        let mut root = Json {
            child: children.as_mut_ptr(),
            // A compiled root may have a second index after its children.
            // This local array has only the original, unsorted slots.
            cap: i32::try_from(children.len()).ok()?,
            ..*source.item()
        };
        // SAFETY: all original fields and the independent replacement
        // outlive this read. The stack root and the local array stay in
        // place until the callback's higher-ranked borrow has ended.
        Some(read(unsafe { PlanRef::from_raw(&raw mut root) }))
    }

    /// Resolve a dotted name with the same segment limits as the file format.
    pub(crate) fn property(self, path: &CStr) -> Self {
        let found = self
            .0
            .and_then(|root| walk_path(root, path, |parent, name| parent.get(name.into())));
        Self(found.and_then(|(parent, name)| parent.get(name.into())))
    }

    /// Read-only access for the native ABI. The pointer has the same
    /// validity as this view. It transfers no ownership.
    pub(crate) fn as_ptr(self) -> *const Json {
        raw(self.0)
    }

    pub(crate) fn stamp(self, seed: u64) -> u64 {
        stamp(seed, self.0)
    }

    pub(crate) fn settings(self) -> Self {
        self.field(c"settings")
    }

    /// Identity, not value equality. Distinct walls may have the same shape.
    pub(crate) fn same_node(self, other: Self) -> bool {
        raw(self.0) == raw(other.0)
    }

    /// Compare values without treating their parent field names as data.
    pub(crate) fn same_value(self, other: Self) -> bool {
        match (self.0, other.0) {
            (Some(a), Some(b)) => a.same_value(b),
            (None, None) => true,
            _ => false,
        }
    }

    pub(crate) fn is_null(self) -> bool {
        self.0.is_none()
    }

    pub(crate) fn count(self) -> i32 {
        self.0.map_or(0, |node| node.item().n)
    }

    /// Resolve an external identity against live children. Never dereference
    /// the candidate, which may belong to a different plan.
    pub(crate) fn child_index(self, candidate: *mut Json) -> Option<i32> {
        if candidate.is_null() {
            return None;
        }
        let index = self
            .0?
            .slots()
            .iter()
            .position(|&child| child == candidate)?;
        i32::try_from(index).ok()
    }

    /// Recover a view only if the candidate still belongs to this list.
    /// The candidate is compared for identity and never dereferenced.
    pub(crate) fn resolve_child(self, candidate: *mut Json) -> Self {
        self.child_index(candidate)
            .map_or(Self::empty(), |i| self.at(i))
    }

    pub(crate) fn at(self, index: i32) -> Self {
        let child = self
            .0
            .and_then(|n| n.slots().get(usize::try_from(index).ok()?))
            .copied();
        // SAFETY: a slot is empty or belongs to the same borrowed tree.
        Self(child.and_then(|p| unsafe { Node::from_raw(p) }))
    }

    pub(crate) fn kind(self) -> i32 {
        self.0.map_or(NIL, Node::kind)
    }

    pub(crate) fn children(self) -> impl Iterator<Item = Self> {
        self.0
            .into_iter()
            .flat_map(|parent| parent.children())
            .map(Self)
    }

    /// This node and its descendants in document order. A wide list
    /// needs just one cursor, even in drawings with large survey arrays.
    pub(crate) fn subtree(self) -> impl Iterator<Item = Self> {
        let mut path = vec![self.children()];
        std::iter::once(self).chain(std::iter::from_fn(move || loop {
            if let Some(child) = path.last_mut()?.next() {
                if child.count() > 0 {
                    path.push(child.children());
                }
                return Some(child);
            }
            path.pop();
        }))
    }

    pub(crate) fn as_text(self) -> &'a CStr {
        self.0
            .filter(|n| n.kind() == STRING)
            .and_then(Node::value)
            .map_or(c"", CText::as_cstr)
    }

    pub(crate) fn id(self) -> &'a CStr {
        self.text(c"id")
    }

    /// Keep a checked position across appends, which can move the backing slots.
    pub(crate) fn id_index(self, id: &CStr) -> Option<i32> {
        self.children()
            .position(|row| row.is(c"id", id))
            .and_then(|index| i32::try_from(index).ok())
    }

    pub(crate) fn find_id(self, id: &CStr) -> Self {
        self.children()
            .find(|n| n.is(c"id", id))
            .unwrap_or(Self(None))
    }

    pub(crate) fn key(self) -> Option<&'a CStr> {
        self.0.and_then(Node::key).map(CText::as_cstr)
    }

    pub(crate) fn text(self, name: &CStr) -> &'a CStr {
        self.field(name).as_text()
    }

    pub(crate) fn is(self, name: &CStr, expected: &CStr) -> bool {
        let value = self
            .field(name)
            .0
            .filter(|n| n.kind() == STRING)
            .and_then(Node::value);
        value.map_or(expected.is_empty(), |s| s == expected.into())
    }

    pub(crate) fn number(self, name: &CStr, fallback: f64) -> f64 {
        self.field(name).as_number(fallback)
    }

    // Property dialogs compare the stored scalar payload, including
    // boolean fields, without coercing strings or replacing defaults.
    pub(crate) fn scalar_number(self) -> f64 {
        self.0.map_or(0., |node| node.item().number)
    }

    pub(crate) fn as_number(self, fallback: f64) -> f64 {
        self.0
            .filter(|n| n.kind() == NUMBER)
            .map_or(fallback, |n| n.item().number)
    }

    pub(crate) fn num(self, name: &CStr) -> f64 {
        self.number(name, 0.0)
    }

    pub(crate) fn option(self, name: &CStr, fallback: bool) -> bool {
        self.field(name)
            .0
            .filter(|n| n.kind() == J_BOOL)
            .map_or(fallback, |n| n.item().number != 0.0)
    }

    pub(crate) fn flag(self, name: &CStr) -> bool {
        self.option(name, false)
    }
}

/// One exclusive edit of a tree. A view or child borrows its parent,
/// so replacing a field while its contents are still in use cannot compile.
/// Missing nodes propagate as empty views and ignore writes.
pub(crate) struct PlanEdit<'a> {
    root: Tree,
    lifetime: PhantomData<&'a mut Json>,
}

impl<'a> PlanEdit<'a> {
    pub(crate) fn missing() -> Self {
        Self {
            root: null_mut(),
            lifetime: PhantomData,
        }
    }

    /// # Safety
    /// The tree must be null or live, editable and exclusively available
    /// for this borrow. No callbacks may edit or release it during the borrow.
    pub(crate) unsafe fn from_raw(root: Tree) -> Self {
        Self {
            root,
            lifetime: PhantomData,
        }
    }

    /// Lend this same root to a helper, preventing access through the
    /// original edit until the shorter borrow has ended.
    pub(crate) fn reborrow(&mut self) -> PlanEdit<'_> {
        PlanEdit {
            root: self.root,
            lifetime: PhantomData,
        }
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut Json {
        self.root
    }

    pub(crate) fn view(&self) -> PlanRef<'_> {
        // SAFETY: the view cannot outlive this shared borrow.
        unsafe { PlanRef::from_raw(self.root) }
    }

    /// End this exclusive edit and lend only a shared view for its remaining lifetime.
    pub(crate) fn into_view(self) -> PlanRef<'a> {
        // SAFETY: the edit is consumed. Its backing owner remains borrowed.
        unsafe { PlanRef::from_raw(self.root) }
    }

    pub(crate) fn field(&mut self, name: &CStr) -> PlanEdit<'_> {
        let child = raw(self.view().field(name).0);
        // SAFETY: the parent remains exclusively borrowed until this edit ends.
        unsafe { PlanEdit::from_raw(child) }
    }

    /// Split disjoint children into independent edits. Missing fields are
    /// inert. Reject duplicates before handing out any child edit.
    pub(crate) fn split_fields<const N: usize>(
        &mut self,
        names: [&CStr; N],
    ) -> Option<[PlanEdit<'_>; N]> {
        let roots = names.map(|key| raw(self.view().field(key).0));
        for (i, root) in roots.iter().enumerate() {
            if !root.is_null() && roots[..i].contains(root) {
                return None;
            }
        }
        // Each non-null root owns a distinct subtree. All edits borrow
        // this same parent, so it cannot be changed while any are in use.
        Some(roots.map(|root| PlanEdit {
            root,
            lifetime: PhantomData,
        }))
    }

    /// Borrow two separate fields for an edit that depends on a sibling.
    pub(crate) fn field_with(&mut self, name: &CStr, other: &CStr) -> (PlanEdit<'_>, PlanRef<'_>) {
        let target = raw(self.view().field(name).0);
        let sibling = raw(self.view().field(other).0);
        assert!(target.is_null() || target != sibling);
        // SAFETY: tree children have separate ownership and neither field
        // can be replaced through the parent for the lifetime of the pair.
        unsafe { (PlanEdit::from_raw(target), PlanRef::from_raw(sibling)) }
    }

    pub(crate) fn set_null(&mut self, name: &CStr) {
        self.replace(name, Owned::new(NIL));
    }

    pub(crate) fn at(&mut self, index: i32) -> PlanEdit<'_> {
        let child = raw(self.view().at(index).0);
        // SAFETY: this exclusively reborrows one child, or null.
        unsafe { PlanEdit::from_raw(child) }
    }

    /// Consume this borrow to lend one nested row for the same lifetime.
    pub(crate) fn into_at(self, index: i32) -> PlanEdit<'a> {
        let child = raw(self.view().at(index).0);
        // SAFETY: self is consumed and the parent stays exclusively borrowed.
        unsafe { PlanEdit::from_raw(child) }
    }

    /// Consume the parent borrow so a nested edit can be returned directly.
    pub(crate) fn into_field(self, name: &CStr) -> PlanEdit<'a> {
        let child = raw(self.view().field(name).0);
        // SAFETY: the parent is consumed and cannot be edited alongside its child.
        unsafe { PlanEdit::from_raw(child) }
    }

    pub(crate) fn replace(&mut self, name: &CStr, value: Owned) {
        // SAFETY: put copies the key and consumes the independent value even on failure.
        unsafe {
            put(self.root, name.as_ptr().cast_mut(), value.into_raw());
        }
    }

    pub(crate) fn copy_field(&mut self, source: PlanRef<'_>, name: &CStr) {
        self.copy_value(name, source.field(name));
    }

    pub(crate) fn copy_value(&mut self, name: &CStr, source: PlanRef<'_>) {
        if let Some(value) = source.duplicate() {
            self.replace(name, value);
        }
    }

    pub(crate) fn copy_property(&mut self, path: &CStr, source: PlanRef<'_>) {
        if let Some(value) = source.duplicate() {
            self.replace_property(path, Some(value));
        }
    }

    /// None removes the leaf. The value, when present, is an independent tree.
    pub(crate) fn replace_property(&mut self, path: &CStr, value: Option<Owned>) -> bool {
        // SAFETY: the native property helper consumes the detached value
        // even on an invalid path. This editor exclusively owns the root.
        unsafe {
            assign_property(
                self.root,
                path.as_ptr().cast_mut(),
                value.map_or(null_mut(), Owned::into_raw),
            )
        }
    }

    /// Publish a detached draft without changing the address or name
    /// that the parent uses for this node. Existing children are released.
    pub(crate) fn replace_contents(&mut self, mut draft: Owned) -> bool {
        self.swap_contents(&mut draft)
    }

    /// Keep both owners and their keys stable, swapping only the values.
    /// A temporary override can then return the original allocation.
    pub(crate) fn swap_contents(&mut self, draft: &mut Owned) -> bool {
        // SAFETY: the edit exclusively borrows the destination. The draft
        // owns a disjoint tree, so neither node can contain the other.
        let Some(target) = (unsafe { self.root.as_mut() }) else {
            return false;
        };
        let next = unsafe { draft.0.as_mut() };
        if target.cap < 0 || next.cap < 0 {
            return false;
        }
        std::mem::swap(&mut target.key, &mut next.key);
        std::mem::swap(target, next);
        true
    }

    pub(crate) fn update_scalar(&mut self, value: f64) {
        // SAFETY: this borrow owns the slot. The edit also clears the old
        // serialized spelling, and ignores nodes that are not numbers.
        unsafe { update_number(self.root, value) }
    }

    pub(crate) fn set_number(&mut self, name: &CStr, value: f64) {
        self.replace(name, Owned::number(value));
    }

    pub(crate) fn set_text(&mut self, name: &CStr, value: &CStr) {
        self.replace(name, Owned::string(Some(value.to_bytes())));
    }

    /// Match the legacy string field representation, where a present
    /// string can have a null payload instead of an allocated empty string.
    pub(crate) fn set_optional_text(&mut self, name: &CStr, value: Option<&CStr>) {
        self.replace(name, Owned::string(value.map(CStr::to_bytes)));
    }

    pub(crate) fn set_numbers(&mut self, name: &CStr, values: &[f64]) {
        let mut list = Owned::empty_array();
        for &value in values {
            list.push(Owned::number(value));
        }
        self.replace(name, list);
    }

    pub(crate) fn set_strings<'s>(
        &mut self,
        name: &CStr,
        values: impl IntoIterator<Item = &'s CStr>,
    ) {
        let mut list = Owned::new(ARRAY);
        for value in values {
            list.push(Owned::string(Some(value.to_bytes())));
        }
        self.replace(name, list);
    }

    pub(crate) fn set_flag(&mut self, name: &CStr, value: bool) {
        self.replace(name, Owned::boolean(value));
    }

    pub(crate) fn default_number(&mut self, name: &CStr, value: f64) {
        if self.view().field(name).is_null() {
            self.set_number(name, value);
        }
    }

    /// Like the native ensure operation, create missing and null fields
    /// without overwriting a field of the wrong type.
    pub(crate) fn ensure_object(&mut self, name: &CStr) -> PlanEdit<'_> {
        match self.view().field(name).kind() {
            NIL => self.replace_object(name),
            OBJECT => (),
            _ => return PlanEdit::missing(),
        }
        self.field(name)
    }

    pub(crate) fn default_object(&mut self, name: &CStr) {
        if self.view().field(name).is_null() {
            self.replace_object(name);
        }
    }

    pub(crate) fn replace_object(&mut self, name: &CStr) {
        self.replace(name, Owned::new(OBJECT));
    }

    /// Create a missing or null list. Leave unrelated field types untouched.
    pub(crate) fn ensure_array(&mut self, name: &CStr) -> PlanEdit<'_> {
        match self.view().field(name).kind() {
            NIL => self.replace(name, Owned::empty_array()),
            ARRAY => (),
            _ => return PlanEdit::missing(),
        }
        self.field(name)
    }

    pub(crate) fn default_array(&mut self, name: &CStr) {
        if self.view().field(name).is_null() {
            self.replace(name, Owned::new(ARRAY));
        }
    }

    /// Keep the existing prefix of an array and append only new rows
    /// from a private draft. An empty source leaves a missing array missing.
    pub(crate) fn extend_missing(&mut self, name: &CStr, source: PlanRef<'_>) {
        let first = self.view().field(name).count();
        if first >= source.count() {
            return;
        }
        self.default_array(name);
        let dest = self.field(name);
        for row in source.children().skip(first as usize) {
            if let Some(item) = row.duplicate() {
                // SAFETY: the editable list owns each new independent node.
                // push also releases the value if the list is unavailable.
                unsafe {
                    push(dest.root, item.into_raw());
                }
            }
        }
    }

    /// Only this module can access the slots directly. Safe edits must
    /// transfer whole owned trees and leave every retained slot initialized.
    fn array_slots(&mut self) -> &mut [Tree] {
        if self.view().kind() != ARRAY || self.view().count() <= 0 {
            return &mut [];
        }
        // SAFETY: a PlanEdit has exclusive use of this editable array.
        // Its initialized prefix contains exactly n child pointers.
        unsafe {
            let list = &mut *self.root;
            slice::from_raw_parts_mut(list.child, list.n as usize)
        }
    }

    /// A successful exchange returns sole ownership of the detached child.
    /// Reject missing slots without changing the list or leaking the draft.
    pub(crate) fn exchange(&mut self, index: i32, value: Owned) -> Option<Owned> {
        let slot = self.array_slots().get_mut(usize::try_from(index).ok()?)?;
        let old = NonNull::new(*slot)?;
        *slot = value.into_raw();
        Some(Owned(old))
    }

    pub(crate) fn append_owned(&mut self, value: Owned) -> bool {
        if self.view().kind() != ARRAY {
            return false;
        }
        // SAFETY: the editable array accepts a detached tree. The native
        // push consumes the value on both success and failure.
        unsafe { !push(self.root, value.into_raw()).is_null() }
    }

    /// Transfer the children of an independent draft, in order. Taking
    /// a child clears its old slot before handing it to the destination.
    pub(crate) fn append_rows(&mut self, mut source: Owned) {
        if self.view().kind() != ARRAY || source.view().kind() != ARRAY {
            return;
        }
        for i in 0..source.node().slots().len() {
            if let Some(row) = source.take_child(i) {
                self.append_owned(row);
            }
        }
    }

    /// Insert before an existing slot, or append at the one-past-end index.
    /// Push can relocate the array, so take the mutable slice only afterwards.
    pub(crate) fn insert_owned(&mut self, index: i32, value: Owned) -> bool {
        if index < 0 || index > self.view().count() || !self.append_owned(value) {
            return false;
        }
        self.array_slots()[index as usize..].rotate_right(1);
        true
    }

    pub(crate) fn swap_slots(&mut self, first: i32, second: i32) -> bool {
        let (a, b) = (first as usize, second as usize);
        let slots = self.array_slots();
        if a >= slots.len() || b >= slots.len() {
            return false;
        }
        slots.swap(a, b);
        true
    }

    pub(crate) fn move_slot(&mut self, from: i32, to: i32) -> bool {
        let (a, b) = (from as usize, to as usize);
        let slots = self.array_slots();
        if a >= slots.len() || b >= slots.len() {
            return false;
        }
        if a < b {
            slots[a..=b].rotate_left(1);
        } else if b < a {
            slots[b..=a].rotate_right(1);
        }
        true
    }

    pub(crate) fn require_array(&mut self, name: &CStr) -> PlanEdit<'_> {
        if self.view().field(name).kind() != ARRAY {
            self.replace(name, Owned::empty_array());
        }
        self.field(name)
    }

    pub(crate) fn append_object(&mut self) -> PlanEdit<'_> {
        // SAFETY: push takes ownership. The returned child borrows the list.
        unsafe { PlanEdit::from_raw(push(self.root, node(OBJECT))) }
    }

    pub(crate) fn reverse_rows(&mut self) {
        self.array_slots().reverse();
    }

    /// Retain object members by their exact key, including dotted inspector
    /// paths. Remove from the end so surviving fields keep their order.
    pub(crate) fn retain_fields(&mut self, mut keep: impl FnMut(&CStr) -> bool) {
        if self.view().kind() != OBJECT {
            return;
        }
        let remove: Vec<_> = self
            .view()
            .children()
            .enumerate()
            .filter(|(_, v)| v.key().is_some_and(|name| !keep(name)))
            .map(|(i, _)| i as i32)
            .collect();
        for index in remove.into_iter().rev() {
            self.remove(index);
        }
    }

    /// Decide what to keep before changing slots. A predicate sees only
    /// live children and cannot observe a partially compacted list.
    pub(crate) fn retain_rows(&mut self, mut keep: impl FnMut(PlanRef<'_>) -> bool) {
        let decisions: Vec<_> = self.view().children().map(&mut keep).collect();
        if decisions.contains(&false) {
            self.retain_slots(&decisions);
        }
    }

    /// Edit children without exposing their parent. Every slot remains
    /// owned and initialized until the last predicate returns.
    pub(crate) fn retain_edits(&mut self, mut keep: impl FnMut(PlanEdit<'_>) -> bool) {
        if self.view().kind() != ARRAY {
            return;
        }
        let decisions: Vec<_> = (0..self.view().count()).map(|i| keep(self.at(i))).collect();
        if decisions.contains(&false) {
            self.retain_slots(&decisions);
        }
    }

    /// Keep the specified original rows in their existing order. An
    /// invalid index leaves the entire list unchanged.
    pub(crate) fn retain_indices(&mut self, indices: impl IntoIterator<Item = i32>) {
        if self.view().kind() != ARRAY {
            return;
        }
        let mut keep = vec![false; self.view().count() as usize];
        for index in indices {
            let Some(slot) = keep.get_mut(index as usize) else {
                return;
            };
            *slot = true;
        }
        if keep.contains(&false) {
            self.retain_slots(&keep)
        }
    }

    /// Preserve the serialized order of existing fields. Missing values
    /// are distinct from a stored null when an endpoint is reversed.
    pub(crate) fn swap_fields(&mut self, first: &CStr, second: &CStr) {
        if first == second || self.view().kind() != OBJECT {
            return;
        }
        let a = self.view().field(first).duplicate();
        let b = self.view().field(second).duplicate();
        for (key, value) in [(first, b), (second, a)] {
            if let Some(value) = value {
                self.replace(key, value)
            } else {
                self.unset(key)
            }
        }
    }

    /// Preserve the display order within each group, including ties.
    pub(crate) fn stable_order_by<K: Ord>(&mut self, key: impl Fn(PlanRef<'_>) -> K) {
        // SAFETY: the array owns each child. Its order can change but no
        // child is replaced or released while the key is being computed.
        self.array_slots()
            .sort_by_key(|&child| key(unsafe { PlanRef::from_raw(child) }));
    }

    /// Detach rows in order, keeping the original list and its allocation.
    /// Removing from the back avoids shifting the rest of a large array.
    pub(crate) fn take_rows(&mut self) -> Vec<Owned> {
        let count = self.array_slots().len();
        let mut rows = Vec::with_capacity(count);
        for index in (0..count).rev() {
            if let Some(row) = self.take_slot(index as i32) {
                rows.push(row);
            }
        }
        rows.reverse();
        rows
    }

    /// Remove an array element without releasing the detached subtree.
    pub(crate) fn take_slot(&mut self, index: i32) -> Option<Owned> {
        let at = usize::try_from(index).ok()?;
        let slots = self.array_slots();
        let old = NonNull::new(*slots.get(at)?)?;
        slots[at..].rotate_left(1);
        *slots.last_mut()? = null_mut();
        // SAFETY: array_slots confirmed the root is an exclusive array
        // with at least one child. Its last slot is now empty.
        unsafe { (*self.root).n -= 1 };
        Some(Owned(old))
    }

    /// Compact an array in one pass without cloning the retained children.
    pub(crate) fn retain_slots(&mut self, keep: &[bool]) {
        if keep.is_empty()
            || self.view().kind() != ARRAY
            || self.view().count() as usize != keep.len()
        {
            return;
        }
        // SAFETY: an editable array owns all its children. The exclusive edit
        // keeps the slots live and no view survives a removal.
        unsafe {
            let array = &mut *self.root;
            let slots = slice::from_raw_parts_mut(array.child, keep.len());
            let mut dest = 0;
            for (i, &retain) in keep.iter().enumerate() {
                if retain {
                    slots.swap(dest, i);
                    dest += 1;
                }
            }
            array.n = dest as i32;
            for slot in &mut slots[dest..] {
                drop(std::mem::take(slot));
            }
        }
    }

    pub(crate) fn remove(&mut self, index: i32) {
        // SAFETY: no outstanding child borrows. remove_at checks the index.
        unsafe { remove_at(self.root, index) }
    }

    pub(crate) fn unset(&mut self, name: &CStr) {
        // SAFETY: no outstanding child borrows. unset only reads the key.
        unsafe { unset(self.root, name.as_ptr().cast_mut()) }
    }

    pub(crate) fn merge_from(&mut self, source: PlanRef<'_>) {
        if source.kind() == OBJECT && self.view().kind() == OBJECT {
            if let Some(fields) = source.duplicate() {
                self.merge(fields);
            }
        }
    }

    pub(crate) fn merge(&mut self, mut source: Owned) {
        if self.view().kind() != OBJECT || source.view().kind() != OBJECT {
            return;
        }
        for index in 0..source.node().slots().len() {
            let Some(item) = source.take_child(index) else {
                continue;
            };
            let Some(name) = item.node().key() else {
                continue;
            };
            let key = name.as_cstr();
            if item.node().kind() == OBJECT && self.view().field(key).kind() == OBJECT {
                self.field(key).merge(item);
            } else {
                // SAFETY: the detached child owns its key. put copies that key
                // before replacing it and takes ownership of the whole child.
                let key = name.0.as_ptr();
                unsafe {
                    put(self.root, key, item.into_raw());
                }
            }
        }
    }
}

fn mix(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    h
}

fn stamp(seed: u64, node: Option<Node>) -> u64 {
    let h = if seed == 0 {
        14695981039346656037
    } else {
        seed
    };
    node.map_or_else(|| mix(h, b"?"), |node| node.stamp(h))
}

/// The only owner of an editable tree. Decoding holds every partial subtree
/// here, so a malformed field releases everything read before it.
pub(crate) struct Owned(NonNull<Json>);

impl Owned {
    /// # Safety
    /// The pointer must be null or a detached editable root from the
    /// native JSON allocator. The caller gives up ownership and all aliases.
    pub(crate) unsafe fn take_root(root: *mut Json) -> Option<Self> {
        NonNull::new(root).map(Self)
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > BYTE_LIMIT {
            return None;
        }
        read(bytes)
    }

    pub(crate) fn nil() -> Self {
        Self::new(NIL)
    }

    pub(crate) fn empty_array() -> Self {
        Self::new(ARRAY)
    }

    pub(crate) fn empty_object() -> Self {
        Self::new(OBJECT)
    }

    // Borrow the allocation for legacy mutation. Callers must not free or
    // reparent the root, or modify it while a PlanRef is in use.
    pub(crate) fn as_mut_ptr(&mut self) -> Tree {
        self.0.as_ptr()
    }

    /// Borrow the root for a read-only native call. The pointer expires
    /// when the owner is dropped and must not be used to mutate the tree.
    pub(crate) fn as_ptr(&self) -> *const Json {
        self.0.as_ptr()
    }

    /// Copy independent scalar settings for a tool. Nested objects often
    /// refer to the active drawing and must not follow a tool through history.
    pub(crate) fn scalar_fields(source: PlanRef<'_>, names: &[&CStr]) -> Option<Self> {
        source.0?;
        let mut result = Self::new(OBJECT);
        for &name in names {
            if let Some(value) = source.field(name).0 {
                if matches!(value.kind(), STRING | NUMBER) {
                    result.push(value.duplicate());
                }
            }
        }
        Some(result)
    }

    pub(crate) fn view(&self) -> PlanRef<'_> {
        PlanRef(Some(self.node()))
    }

    pub(crate) fn edit(&mut self) -> PlanEdit<'_> {
        PlanEdit {
            root: self.0.as_ptr(),
            lifetime: PhantomData,
        }
    }

    fn with_value(kind: i32, number: f64, value: Option<&[u8]>) -> Self {
        // SAFETY: `resize` returns enough aligned space for one node, or aborts.
        // The node is complete before anything else can see it.
        unsafe {
            let j = resize(null_mut(), size_of::<Json>()).cast::<Json>();
            j.write(Json {
                key: null_mut(),
                value: value.map_or(null_mut(), own_bytes),
                number,
                kind,
                n: 0,
                cap: 0,
                child: null_mut(),
            });
            Self(NonNull::new_unchecked(j))
        }
    }

    fn new(kind: i32) -> Self {
        Self::with_value(kind, 0.0, None)
    }

    pub(crate) fn number(x: f64) -> Self {
        Self::with_value(NUMBER, x, None)
    }

    pub(crate) fn boolean(b: bool) -> Self {
        Self::with_value(J_BOOL, f64::from(u8::from(b)), None)
    }

    pub(crate) fn text(s: &CStr) -> Self {
        Self::string(Some(s.to_bytes()))
    }

    fn string(s: Option<&[u8]>) -> Self {
        Self::with_value(STRING, 0.0, s)
    }

    fn set_key(&mut self, name: &[u8]) {
        let name = own_bytes(name);
        // SAFETY: We are the sole owner of this node and its current key.
        unsafe { free(ptr::replace(&raw mut (*self.0.as_ptr()).key, name).cast()) };
    }

    /// As with the exported function, an object requires a named child.
    fn push(&mut self, child: Owned) {
        // SAFETY: Both trees are editable and have separate owners.
        unsafe { push(self.0.as_ptr(), child.into_raw()) };
    }

    /// Consume an object, retaining just one named child with its original
    /// key. Other children are still released by the normal destructor.
    pub(crate) fn into_field(mut self, name: &CStr) -> Option<Self> {
        if self.view().kind() != OBJECT {
            return None;
        }
        let index = self.node().position(name.into())?;
        self.take_child(index)
    }

    /// Detach one entry, leaving a null slot for the normal destructor.
    fn take_child(&mut self, index: usize) -> Option<Self> {
        self.node().slots().get(index)?;
        // SAFETY: this slot is in bounds and only this tree owns the child.
        let child = unsafe { self.0.as_ref().child.add(index).replace(null_mut()) };
        NonNull::new(child).map(Self)
    }

    fn node(&self) -> Node<'_> {
        Node(self.0, PhantomData)
    }

    pub(crate) fn into_raw(self) -> Tree {
        ManuallyDrop::new(self).0.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: We are the sole owner of this tree.
        unsafe { drop(self.0.as_ptr()) }
    }
}

// The native ABI. Callers pass null for an absent field, and otherwise pass
// well-formed trees and terminated text. A `Node` is not used after an edit.

#[inline]
fn raw(node: Option<Node>) -> Tree {
    node.map_or(null_mut(), |node| node.0.as_ptr())
}

#[no_mangle]
pub extern "C" fn node(kind: i32) -> Tree {
    Owned::new(kind).into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn drop(j: Tree) {
    let Some(node) = Node::from_raw(j) else {
        return;
    };
    if node.compiled() {
        if node.item().cap == i32::MIN {
            super::files::drop_catalog(j);
        }
        return;
    }
    for &child in node.slots() {
        drop(child);
    }
    let item = j.read();
    free(item.child.cast());
    free(item.value.cast());
    free(item.key.cast());
    free(j.cast());
}

#[no_mangle]
pub unsafe extern "C" fn push(a: Tree, c: Tree) -> Tree {
    let (list, child) = (Node::from_raw(a), Node::from_raw(c));
    if child.is_some_and(Node::compiled) {
        return null_mut();
    }
    let accepted = list.zip(child).is_some_and(|(list, child)| {
        let item = list.item();
        (item.kind == ARRAY || (item.kind == OBJECT && child.key().is_some()))
            && (0..=item.cap).contains(&item.n)
            && item.n <= i32::MAX / 2
    });
    if !accepted {
        drop(c);
        return null_mut();
    }
    let mut children = CrtVec::from_raw((*a).child, (*a).n as usize, (*a).cap as usize);
    if children.spare() == 0 {
        children.reallocate((2 * children.capacity).max(4));
    }
    children.push(c);
    let (child, n, cap) = children.into_raw();
    (*a).child = child;
    (*a).n = n as i32;
    (*a).cap = cap as i32;
    c
}

#[no_mangle]
pub unsafe extern "C" fn copy(j: Tree) -> Tree {
    Node::from_raw(j).map_or(null_mut(), |node| node.duplicate().into_raw())
}

#[no_mangle]
pub unsafe extern "C" fn get(j: Tree, key: Text) -> Tree {
    match (Node::from_raw(j), CText::from_raw(key)) {
        (Some(node), Some(name)) => raw(node.get(name)),
        _ => null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn find_id(a: Tree, s: Text) -> Tree {
    let (Some(list), Some(id)) = (Node::from_raw(a), CText::from_raw(s)) else {
        return null_mut();
    };
    let found = list.children().find(|item| {
        let field = item.and_then(|item| item.get(c"id".into()));
        match field.filter(|field| field.kind() == STRING) {
            Some(field) => field.value() == Some(id),
            // An item without a text ID matches an empty one.
            None => id == c"".into(),
        }
    });
    raw(found.flatten())
}

#[no_mangle]
pub unsafe extern "C" fn put(j: Tree, key: Text, c: Tree) -> Tree {
    if Node::from_raw(c).is_some_and(Node::compiled) {
        return null_mut();
    }
    let object = Node::from_raw(j).filter(|j| j.kind() == OBJECT && !j.compiled());
    let (Some(object), Some(name), false) = (object, CText::from_raw(key), c.is_null()) else {
        drop(c);
        return null_mut();
    };
    let index = object.position(name);
    // The caller may pass the current key or a pointer into the old value.
    let name = own_bytes(name.bytes());
    free(ptr::replace(&raw mut (*c).key, name).cast());
    let Some(i) = index else {
        return push(j, c);
    };
    let old = (*j).child.add(i).replace(c);
    if old != c {
        drop(old);
    }
    c
}

#[no_mangle]
pub unsafe extern "C" fn remove_at(a: Tree, i: i32) {
    if a.is_null() || i < 0 || i >= (*a).n || (*a).cap < 0 {
        return;
    }
    let i = i as usize;
    let children = slice::from_raw_parts_mut((*a).child, (*a).n as usize);
    let old = children[i];
    if !old.is_null() {
        children.copy_within(i + 1.., i);
        (*a).n -= 1;
        drop(old);
    }
}

#[no_mangle]
pub unsafe extern "C" fn unset(j: Tree, key: Text) {
    let object = Node::from_raw(j).filter(|j| j.kind() == OBJECT);
    if let (Some(object), Some(name)) = (object, CText::from_raw(key)) {
        if let Some(i) = object.position(name) {
            remove_at(j, i as i32);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ensure(j: Tree, key: Text, kind: i32) -> Tree {
    let child = get(j, key);
    match Node::from_raw(child).map_or(NIL, Node::kind) {
        NIL => put(j, key, node(kind)),
        current if current == kind => child,
        _ => null_mut(),
    }
}

/// One terminated name from a dotted path.
struct Segment([u8; 128]);

impl Segment {
    fn new(name: &[u8]) -> Option<Self> {
        let mut text = [0; 128];
        // Leave room for the terminator.
        if name.is_empty() || name.len() >= text.len() {
            return None;
        }
        text[..name.len()].copy_from_slice(name);
        Some(Self(text))
    }

    fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }
}

/// Follow every name but the last, and return its parent with that name. The
/// step finds or creates a field below each parent along the way.
fn walk_path<T>(
    mut parent: T,
    path: &CStr,
    mut step: impl FnMut(T, &CStr) -> Option<T>,
) -> Option<(T, &CStr)> {
    let mut path = path.to_bytes_with_nul();
    while let Some(dot) = path.iter().position(|&b| b == b'.') {
        parent = step(parent, Segment::new(&path[..dot])?.as_cstr())?;
        path = &path[dot + 1..];
    }
    Some((parent, CStr::from_bytes_until_nul(path).ok()?))
}

#[no_mangle]
pub unsafe extern "C" fn property(root: Tree, path: Text) -> Tree {
    if path.is_null() {
        return null_mut();
    }
    // SAFETY: reads a live tree and a terminated path during this call only.
    unsafe { PlanRef::from_raw(root).property(CStr::from_ptr(path)) }
        .as_ptr()
        .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn assign_property(root: Tree, path: Text, value: Tree) -> bool {
    let target = NonNull::new(root)
        .zip(CText::from_raw(path))
        .and_then(|(root, path)| {
            walk_path(root, path.as_cstr(), |parent, name| {
                let name = name.as_ptr().cast_mut();
                NonNull::new(ensure(parent.as_ptr(), name, OBJECT))
            })
        });
    let Some((parent, name)) = target else {
        // Without a parent this only releases the value.
        put(null_mut(), null_mut(), value);
        return false;
    };
    let (parent, name) = (parent.as_ptr(), name.as_ptr().cast_mut());
    if value.is_null() {
        unset(parent, name);
        true
    } else {
        !put(parent, name, value).is_null()
    }
}

/// # Safety
/// Both pointers must be null or live trees. The destination must be
/// editable. The source may be part of the destination, or vice versa.
#[no_mangle]
pub unsafe extern "C" fn merge_fields(dst: Tree, src: Tree) {
    if dst == src {
        return;
    }
    let Some(target) = (unsafe { Node::from_raw(dst) }) else {
        return;
    };
    if target.kind() != OBJECT || target.compiled() {
        return;
    }
    let Some(source) = (unsafe { Node::from_raw(src) }).filter(|s| s.kind() == OBJECT) else {
        return;
    };
    // A merge can replace the field holding its own source. Snapshot before
    // the first write, then transfer each copied child directly.
    let snapshot = source.duplicate();
    unsafe { PlanEdit::from_raw(dst) }.merge(snapshot);
}

#[no_mangle]
pub unsafe extern "C" fn string_value(s: Text) -> Tree {
    Owned::string(CText::from_raw(s).map(CText::bytes)).into_raw()
}

fn whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t')
}

/// Trim text in place. The final byte is its terminator.
fn trim_in_place(text: &mut [u8]) {
    let Some(len) = text.len().checked_sub(1) else {
        return;
    };
    let visible = |&b: &u8| !whitespace(b);
    let start = text[..len].iter().position(visible).unwrap_or(len);
    let end = text[..len]
        .iter()
        .rposition(visible)
        .map_or(start, |i| i + 1);
    text.copy_within(start..end, 0);
    text[end - start] = 0;
}

#[no_mangle]
pub unsafe extern "C" fn trim_field(j: Tree, key: Text) -> Text {
    let item = get(j, key);
    if item.is_null() || (*item).kind != STRING || (*item).value.is_null() {
        return c"".as_ptr().cast_mut();
    }
    let s = (*item).value;
    if (*item).cap >= 0 {
        let len = CStr::from_ptr(s).count_bytes();
        trim_in_place(slice::from_raw_parts_mut(s.cast(), len + 1));
    }
    s
}

#[no_mangle]
pub unsafe extern "C" fn setstr(j: Tree, key: Text, s: Text) {
    put(j, key, string_value(s));
}

#[no_mangle]
pub unsafe extern "C" fn setnum(j: Tree, key: Text, x: f64) {
    put(j, key, Owned::number(x).into_raw());
}

#[no_mangle]
pub unsafe extern "C" fn update_number(value: Tree, x: f64) {
    let changed = |j: Node| !j.compiled() && j.kind() == NUMBER && j.item().number != x;
    if Node::from_raw(value).is_some_and(changed) {
        // An edited coordinate must no longer serialize its original spelling.
        free(ptr::replace(&raw mut (*value).value, null_mut()).cast());
        (*value).number = x;
    }
}

#[no_mangle]
pub unsafe extern "C" fn push_number(a: Tree, x: f64) {
    if Node::from_raw(a).is_some_and(|a| a.kind() == ARRAY) {
        push(a, Owned::number(x).into_raw());
    }
}

#[no_mangle]
pub unsafe extern "C" fn setbool(j: Tree, key: Text, b: bool) {
    put(j, key, Owned::boolean(b).into_raw());
}

#[no_mangle]
pub unsafe extern "C" fn number(j: Tree, key: Text, fallback: f64) -> f64 {
    match Node::from_raw(get(j, key)) {
        Some(node) if node.kind() == NUMBER => node.item().number,
        _ => fallback,
    }
}

struct Reader<'a> {
    rest: &'a [u8],
    remaining: usize,
}

impl<'a> Reader<'a> {
    #[inline]
    fn literal(&mut self, token: &[u8]) -> Option<()> {
        self.rest = self.rest.strip_prefix(token)?;
        Some(())
    }

    #[inline]
    fn consume(&mut self, b: u8) -> bool {
        self.literal(&[b]).is_some()
    }

    #[inline]
    fn skip_space(&mut self) {
        while let [b, rest @ ..] = self.rest {
            if !whitespace(*b) {
                break;
            }
            self.rest = rest;
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let (digits, rest) = self.rest.split_first_chunk::<4>()?;
        self.rest = rest;
        digits
            .iter()
            .try_fold(0, |code, &b| Some(code * 16 + char::from(b).to_digit(16)?))
    }

    fn escape(&mut self) -> Option<char> {
        let (&code, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(match code {
            b'"' | b'\\' | b'/' => char::from(code),
            b'b' => '\x08',
            b'f' => '\x0c',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let mut value = self.hex4()?;
                if (0xd800..0xdc00).contains(&value) {
                    self.literal(br"\u")?;
                    let low = self.hex4()?;
                    if !(0xdc00..0xe000).contains(&low) {
                        return None;
                    }
                    value = 0x10000 + ((value - 0xd800) << 10) + (low - 0xdc00);
                }
                // Text crossing the desktop ABI cannot contain an internal NUL.
                return char::from_u32(value).filter(|&c| c != '\0');
            }
            _ => return None,
        })
    }

    fn string(&mut self) -> Option<Cow<'a, [u8]>> {
        self.literal(b"\"")?;
        // The input passed UTF-8 validation on entry. Only escapes need a
        // temporary buffer. Most keys and values borrow directly from the file.
        let mut decoded = Vec::new();
        loop {
            let end = self
                .rest
                .iter()
                .position(|&b| b < 32 || b == b'"' || b == b'\\')?;
            let (plain, tail) = self.rest.split_at(end);
            let (&stop, rest) = tail.split_first()?;
            self.rest = rest;
            if stop == b'"' && decoded.is_empty() {
                return Some(Cow::Borrowed(plain));
            }
            decoded.extend_from_slice(plain);
            match stop {
                b'"' => return Some(Cow::Owned(decoded)),
                b'\\' => {
                    let c = self.escape()?;
                    decoded.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                _ => return None,
            }
        }
    }

    fn digits(&mut self) -> Option<()> {
        let n = self.rest.iter().take_while(|b| b.is_ascii_digit()).count();
        self.rest = &self.rest[n..];
        (n != 0).then_some(())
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
        let token = &start[..start.len() - self.rest.len()];
        if token.len() > 128 {
            return None;
        }
        // Like strtod, this gives the nearest double with ties to even.
        let x: f64 = std::str::from_utf8(token).ok()?.parse().ok()?;
        x.is_finite()
            .then(|| Owned::with_value(NUMBER, x, Some(token)))
    }

    fn array(&mut self, depth: usize) -> Option<Owned> {
        self.literal(b"[")?;
        let mut result = Owned::new(ARRAY);
        self.skip_space();
        if self.consume(b']') {
            return Some(result);
        }
        loop {
            result.push(self.value(depth + 1, false)?);
            self.skip_space();
            if self.consume(b']') {
                return Some(result);
            }
            self.literal(b",")?;
        }
    }

    fn object(&mut self, depth: usize) -> Option<Owned> {
        self.literal(b"{")?;
        let mut result = Owned::new(OBJECT);
        self.skip_space();
        if self.consume(b'}') {
            return Some(result);
        }
        for index in 0..MEMBER_LIMIT {
            self.skip_space();
            let name = self.string()?;
            self.skip_space();
            self.literal(b":")?;
            let mut child = self.value(depth + 1, *name == *b"supplier")?;
            child.set_key(&name);
            if index < SMALL_OBJECT && result.node().position(child.node().key()?).is_some() {
                return None;
            }
            result.push(child);
            self.skip_space();
            if self.consume(b'}') {
                let repeated = index >= SMALL_OBJECT && has_repeated_key(result.node());
                return (!repeated).then_some(result);
            }
            self.literal(b",")?;
        }
        None
    }

    fn value(&mut self, depth: usize, supplier: bool) -> Option<Owned> {
        if depth > DEPTH_LIMIT || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        self.skip_space();
        let first = *self.rest.first()?;
        match first {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            // This entire token, in the supplier field only, means
            // "unassigned" in the original materials list format.
            b'"' if supplier && self.literal(NO_SUPPLIER).is_some() => {
                Some(Owned::string(Some(b"#none")))
            }
            b'"' => Some(Owned::string(Some(&self.string()?))),
            b'-' | b'0'..=b'9' => self.number(),
            b't' => self.literal(b"true").map(|()| Owned::boolean(true)),
            b'f' => self.literal(b"false").map(|()| Owned::boolean(false)),
            b'n' => self.literal(b"null").map(|()| Owned::new(NIL)),
            _ => None,
        }
    }
}

/// Sort a temporary list, keeping the original member order intact for history
/// and round trips. Only large objects need this.
fn has_repeated_key(object: Node) -> bool {
    let mut names: Vec<_> = object.children().flatten().filter_map(Node::key).collect();
    names.sort_unstable();
    names.windows(2).any(|pair| pair[0] == pair[1])
}

fn read(bytes: &[u8]) -> Option<Owned> {
    std::str::from_utf8(bytes).ok()?;
    let mut reader = Reader {
        rest: bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
        remaining: VALUE_LIMIT,
    };
    let result = reader.value(0, false)?;
    reader.skip_space();
    reader.rest.is_empty().then_some(result)
}

#[no_mangle]
pub unsafe extern "C" fn parse(s: Text, len: usize) -> Tree {
    if s.is_null() || len > BYTE_LIMIT {
        return null_mut();
    }
    Owned::from_bytes(slice::from_raw_parts(s.cast(), len)).map_or(null_mut(), Owned::into_raw)
}

// Write straight to a CRT buffer so callers can free it without a copy.
struct Writer {
    out: CrtVec<u8>,
    values: usize,
    limit: usize,
}

impl Writer {
    const fn new() -> Self {
        Self {
            out: CrtVec::new(),
            values: 0,
            limit: BYTE_LIMIT,
        }
    }

    #[cold]
    fn grow(&mut self, n: usize) -> Option<()> {
        if n > self.limit - self.out.len {
            return None;
        }
        let need = self.out.len + n + 1;
        self.out
            .reallocate((need + need / 2 + 16).min(self.limit + 1));
        Some(())
    }

    /// Always leaves room for the terminator.
    #[inline]
    fn append(&mut self, bytes: &[u8]) -> Option<()> {
        if bytes.len() >= self.out.spare() {
            self.grow(bytes.len())?;
        }
        self.out.extend(bytes);
        Some(())
    }

    fn quote(&mut self, s: CText) -> Option<()> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let bytes = s.bytes();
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
                let (high, low) = (HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]);
                self.append(&[b'\\', b'u', b'0', b'0', high, low])?;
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

    fn integer(&mut self, integer: i32) -> Option<()> {
        let mut buffer = [0u8; 11];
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
        self.append(&buffer[i..])
    }

    /// Match the Windows CRT's exact `%.17g` rounding and exponent spelling:
    /// 17 significant digits with ties to even, less any trailing zeros.
    fn float(&mut self, x: f64) -> Option<()> {
        // Large enough for 18 characters of mantissa and an exponent.
        let mut buffer = [0u8; 32];
        let mut unused = &mut buffer[..];
        write!(unused, "{:.16e}", x.abs()).ok()?;
        let len = 32 - unused.len();
        let text = std::str::from_utf8(&buffer[..len]).ok()?;
        let (mantissa, exponent) = text.split_once('e')?;
        let exponent: i32 = exponent.parse().ok()?;
        let (first, fraction) = mantissa.as_bytes().split_first()?;
        let mut digits = [*first; 17];
        digits[1..].copy_from_slice(fraction.strip_prefix(b".")?);
        let used = digits.iter().rposition(|&b| b != b'0').map_or(1, |i| i + 1);

        if x.is_sign_negative() {
            self.append(b"-")?;
        }
        if (-4..0).contains(&exponent) {
            self.append(&b"0.000"[..(1 - exponent) as usize])?;
            return self.append(&digits[..used]);
        }
        let fixed = (0..17).contains(&exponent);
        let point = if fixed { exponent as usize + 1 } else { 1 };
        self.append(&digits[..point])?;
        if used > point {
            self.append(b".")?;
            self.append(&digits[point..used])?;
        }
        if fixed {
            return Some(());
        }
        self.append(if exponent < 0 { b"e-" } else { b"e+" })?;
        if exponent.abs() < 10 {
            self.append(b"0")?;
        }
        self.integer(exponent.abs())
    }

    fn number(&mut self, node: Node) -> Option<()> {
        let x = node.item().number;
        if !x.is_finite() {
            return None;
        }
        if let Some(spelling) = node.value() {
            return self.append(spelling.bytes());
        }
        // Most freshly authored numbers are integer coordinates and counters.
        // This path also canonicalizes negative zero without a separate edit.
        let integer = x as i32;
        if f64::from(integer) == x {
            self.integer(integer)
        } else {
            self.float(x)
        }
    }

    /// The offsets locate each child of the root, then the end of its text.
    fn emit(
        &mut self,
        node: Option<Node>,
        mut offsets: Option<&mut Vec<usize>>,
        depth: usize,
    ) -> Option<()> {
        if depth > DEPTH_LIMIT || self.values == VALUE_LIMIT {
            return None;
        }
        self.values += 1;
        let node = node?;
        match node.kind() {
            kind @ (OBJECT | ARRAY) => {
                let object = kind == OBJECT;
                let n = usize::try_from(node.item().n).ok()?;
                if object && n > MEMBER_LIMIT {
                    return None;
                }
                self.append(if object { b"{" } else { b"[" })?;
                for (i, child) in node.children().enumerate() {
                    if i != 0 {
                        self.append(b",")?;
                    }
                    if let Some(offsets) = offsets.as_deref_mut() {
                        offsets.push(self.out.len);
                    }
                    if object {
                        self.quote(child?.key()?)?;
                        self.append(b":")?;
                    }
                    self.emit(child, None, depth + 1)?;
                }
                self.append(if object { b"}" } else { b"]" })?;
                if let Some(offsets) = offsets {
                    offsets.push(self.out.len);
                }
                Some(())
            }
            STRING => {
                let supplier = node.key() == Some(c"supplier".into());
                if supplier && node.value() == Some(c"#none".into()) {
                    self.append(NO_SUPPLIER)
                } else {
                    self.quote(node.value()?)
                }
            }
            NUMBER => self.number(node),
            J_BOOL if node.item().number != 0.0 => self.append(b"true"),
            J_BOOL => self.append(b"false"),
            _ => self.append(b"null"),
        }
    }
}

/// The encoded allocation remains owned through the entire synchronous write.
pub(crate) struct Encoded(CrtVec<u8>);
impl Encoded {
    /// Transfer one terminated copy to a native document or caller.
    pub(crate) fn into_raw(mut self) -> Text {
        self.0.push(0);
        self.0.into_raw().0.cast()
    }

    /// Assemble already encoded object members without a second plan-sized copy.
    pub(crate) fn join_fields<'a>(
        len: usize,
        fields: impl Iterator<Item = &'a [u8]>,
    ) -> Option<Self> {
        if !(2..=BYTE_LIMIT).contains(&len) {
            return None;
        }
        let mut writer = Writer {
            out: CrtVec::with_capacity(len + 1),
            limit: len,
            ..Writer::new()
        };
        writer.append(b"{")?;
        for (i, field) in fields.enumerate() {
            if i > 0 {
                writer.append(b",")?;
            }
            writer.append(field)?;
        }
        writer.append(b"}")?;
        (writer.out.len == len).then_some(Self(writer.out))
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        // SAFETY: successful serialization emits at least one byte.
        // All bytes up to len have been initialized, within BYTE_LIMIT.
        unsafe { slice::from_raw_parts(self.0.ptr, self.0.len) }
    }
}

impl PlanRef<'_> {
    /// Each offset marks the start of a member. The last marks the end of
    /// the encoded container, including its closing delimiter.
    pub(crate) fn encode_members(self) -> Option<(Encoded, Vec<usize>)> {
        let node = self.0?;
        if !matches!(node.kind(), OBJECT | ARRAY) {
            return None;
        }
        let mut starts = Vec::new();
        let mut writer = Writer::new();
        writer.emit(Some(node), Some(&mut starts), 0)?;
        Some((Encoded(writer.out), starts))
    }

    pub(crate) fn encode_bounded(self, limit: usize) -> Option<Encoded> {
        let mut writer = Writer {
            limit: limit.min(BYTE_LIMIT),
            ..Writer::new()
        };
        writer.emit(self.0, None, 0)?;
        Some(Encoded(writer.out))
    }
}

#[no_mangle]
pub unsafe extern "C" fn encode(j: Tree) -> Text {
    encode_fields(j, null_mut())
}

/// When present, `offsets` has room for one more entry than `j` has children.
#[no_mangle]
pub unsafe extern "C" fn encode_fields(j: Tree, offsets: *mut usize) -> Text {
    // SAFETY: the caller lends a readable tree for this call.
    let plan = unsafe { PlanRef::from_raw(j) };
    if offsets.is_null() || !matches!(plan.kind(), OBJECT | ARRAY) {
        return plan
            .encode_bounded(BYTE_LIMIT)
            .map_or(null_mut(), Encoded::into_raw);
    }
    let Some((encoded, starts)) = plan.encode_members() else {
        return null_mut();
    };
    // SAFETY: the caller provides one writable slot per child plus one
    // for the end. The temporary vector is private to this call.
    unsafe { ptr::copy_nonoverlapping(starts.as_ptr(), offsets, starts.len()) };
    encoded.into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn json_stamp(seed: u64, j: Tree) -> u64 {
    stamp(seed, Node::from_raw(j))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn retain_indices_is_atomic_and_preserves_original_order() {
        let mut rows = Owned::from_bytes(br#"["a","b","c","d"]"#).unwrap();
        let stamp = rows.view().stamp(0);
        for invalid in [-1, 4, i32::MAX] {
            rows.edit().retain_indices([2, invalid]);
            assert_eq!(rows.view().stamp(0), stamp);
        }
        rows.edit().retain_indices([3, 1, 1]);
        assert_eq!(rows.view().count(), 2);
        assert_eq!(rows.view().at(0).as_text(), c"b");
        assert_eq!(rows.view().at(1).as_text(), c"d");
        rows.edit().retain_indices([]);
        assert_eq!(rows.view().count(), 0);
    }

    #[test]
    fn swapping_fields_preserves_explicit_null_and_absent_keys() {
        let mut row = Owned::from_bytes(br#"{"a":null,"b":"B"}"#).unwrap();
        row.edit().swap_fields(c"a", c"c");
        assert!(row.view().field(c"a").is_null());
        assert!(!row.view().field(c"c").is_null());
        assert_eq!(row.view().field(c"c").kind(), NIL);
        row.edit().swap_fields(c"b", c"c");
        assert_eq!(row.view().text(c"c"), c"B");
        assert_eq!(row.view().count(), 2);
        let stamp = row.view().stamp(0);
        row.edit().swap_fields(c"c", c"c");
        assert_eq!(row.view().stamp(0), stamp);
    }

    #[test]
    fn insert_and_move_check_bounds_before_transferring_children() {
        let mut rows = Owned::empty_array();
        let first = Owned::text(c"A");
        let original = first.as_ptr();
        assert!(rows.edit().insert_owned(0, first));
        for i in 0..32 {
            assert!(rows.edit().insert_owned(0, Owned::number(i.into())));
        }
        assert_eq!(rows.view().at(32).as_ptr(), original);
        assert!(rows.edit().move_slot(32, 1));
        assert_eq!(rows.view().at(1).as_ptr(), original);
        assert!(rows.edit().swap_slots(1, 0));
        assert!(rows.edit().move_slot(0, 32));
        assert_eq!(rows.view().at(32).as_ptr(), original);
        let stamp = rows.view().stamp(0);
        for i in [-1, 34, i32::MAX] {
            assert!(!rows.edit().insert_owned(i, Owned::text(c"unused")));
            assert!(!rows.edit().move_slot(0, i));
            assert!(!rows.edit().swap_slots(i, 0));
        }
        assert_eq!(rows.view().stamp(0), stamp);
        assert!(!Owned::empty_object()
            .edit()
            .insert_owned(0, Owned::number(0.0)));
        assert!(!rows.edit().move_slot(33, 33));
        assert!(!rows.edit().swap_slots(33, 33));
        assert!(rows.edit().take_slot(-1).is_none());
        assert!(rows.edit().take_slot(33).is_none());
        let detached = rows.edit().take_slot(32).unwrap();
        assert_eq!(detached.as_ptr(), original);
        assert_eq!(rows.view().count(), 32);
        std::mem::drop(rows);
        assert_eq!(detached.view().as_text(), c"A");
    }

    // The CRT remains the reference for number text, but only in these tests.
    extern "C" {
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

    fn crt_format(x: f64) -> Vec<u8> {
        const STANDARD_SNPRINTF: u64 = 1 << 1;
        const STANDARD_ROUNDING: u64 = 1 << 5;
        let mut buffer = [0u8; 48];
        // The only argument in a Windows x64 va_list is one 8-byte double.
        let n = unsafe {
            __stdio_common_vsprintf(
                STANDARD_SNPRINTF | STANDARD_ROUNDING,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                c"%.17g".as_ptr(),
                null_mut(),
                ptr::from_ref(&x).cast(),
            )
        };
        buffer[..n as usize].to_vec()
    }

    fn random(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn text(node: Node) -> Option<Vec<u8>> {
        let mut writer = Writer::new();
        writer.emit(Some(node), None, 0)?;
        writer.out.push(0);
        let s = unsafe { CStr::from_ptr(writer.out.ptr.cast()) };
        Some(s.to_bytes().to_vec())
    }

    #[test]
    fn detached_rows_keep_order_and_outlive_the_old_array() {
        let mut list = Owned::from_bytes(br#"[1,{"n":"two"},3]"#).unwrap();
        let mut rows = list.edit().take_rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(list.view().count(), 0);
        list.edit().append_owned(Owned::number(99.));
        std::mem::drop(list);
        assert_eq!(rows[0].view().as_number(0.), 1.);
        assert_eq!(rows[1].view().text(c"n"), c"two");
        assert_eq!(rows[2].view().as_number(0.), 3.);
        assert!(rows[1].edit().take_rows().is_empty());
        rows[1].edit().set_optional_text(c"n", None);
        assert_eq!(rows[1].view().field(c"n").kind(), STRING);
        assert_eq!(rows[1].view().text(c"n"), c"");
    }

    fn round_trip(input: &[u8]) -> Option<Vec<u8>> {
        text(read(input)?.node())
    }

    fn name(s: &CStr) -> Text {
        s.as_ptr().cast_mut()
    }

    #[test]
    fn history_owns_only_the_requested_scalar_settings() {
        let saved = {
            let original =
                read(br#"{"def":"door","width":43.5,"style":{"id":1},"unused":17}"#).unwrap();
            Owned::scalar_fields(original.view(), &[c"width", c"def", c"style", c"missing"])
                .unwrap()
        };
        assert_eq!(saved.view().text(c"def"), c"door");
        assert_eq!(saved.view().number(c"width", 0.0), 43.5);
        assert_eq!(
            text(saved.node()).unwrap(),
            br#"{"width":43.5,"def":"door"}"#
        );
    }

    #[test]
    fn undo_encoding_owns_member_offsets_and_checks_reassembled_lengths() {
        let (encoded, starts) = {
            let tree = read(br#"{"a":[3,4],"b":{"v":"x"}}"#).unwrap();
            tree.view().encode_members().unwrap()
        };
        assert_eq!(starts, [1, 11, encoded.as_bytes().len()]);
        let fields = [
            &encoded.as_bytes()[1..10],
            &encoded.as_bytes()[11..encoded.as_bytes().len() - 1],
        ];
        let len = encoded.as_bytes().len();
        let joined = Encoded::join_fields(len, fields.into_iter()).unwrap();
        assert_eq!(joined.as_bytes(), encoded.as_bytes());
        for wrong in [0, 1, len - 1, len + 1, usize::MAX] {
            assert!(Encoded::join_fields(wrong, fields.into_iter()).is_none());
        }
        let empty = read(b"{}").unwrap();
        assert_eq!(empty.view().encode_members().unwrap().1, [2]);
        assert!(read(b"5").unwrap().view().encode_members().is_none());
    }

    #[test]
    fn preserve_original_precision_and_round_edits_like_windows() {
        unsafe {
            let input = br#"[9007199254740993,0,-0]"#;
            let root = parse(input.as_ptr().cast_mut().cast(), input.len());
            let root = Owned(NonNull::new(root).unwrap());
            let children = (*root.0.as_ptr()).child;
            update_number(*children.add(1), 1807935514710988.25);
            let mut offsets = [0; 4];
            let result = encode_fields(root.0.as_ptr(), offsets.as_mut_ptr());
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
            let root = parse(input.as_ptr().cast_mut().cast(), input.len());
            let root = Owned(NonNull::new(root).unwrap());
            let j = root.0.as_ptr();
            let p = resize((*j).child.cast(), 6 * size_of::<Tree>()).cast::<Tree>();
            (*j).child = p;
            for (i, source) in [1, 2, 0].into_iter().enumerate() {
                p.add(3 + i).write(*p.add(source));
            }
            (*j).cap = -1;
            let name = c"a".as_ptr().cast_mut();
            assert_eq!(number(j, name, 0.0), 1.0);
            assert!(get(j, c"d".as_ptr().cast_mut()).is_null());
            let edit = Owned(NonNull::new(copy(j)).unwrap());
            let edit = edit.0.as_ptr();
            setnum(edit, name, 9.0);
            assert_eq!(number(edit, name, 0.0), 9.0);
            setnum(j, name, 9.0);
            let result = encode(j);
            assert!(!result.is_null());
            assert_eq!(CStr::from_ptr(result).to_bytes(), input);
            free(result.cast());
            (*j).cap = 6;
        }
    }

    #[test]
    fn number_text_matches_the_windows_runtime() {
        let mut seed = 0x9e3779b97f4a7c15;
        let mut values = vec![
            0.1,
            -0.1,
            0.5,
            1e-4,
            f64::from_bits(1e-4f64.to_bits() - 1),
            1e-5,
            1e16,
            1e17,
            f64::from_bits(1e17f64.to_bits() - 1),
            123456789012345680.0,
            2147483648.0,
            -2147483649.0,
            1e100,
            f64::MAX,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            1807935514710988.25,
            1807935514710988.75,
        ];
        for _ in 0..100_000 {
            let bits = random(&mut seed);
            values.push(f64::from_bits(bits));
            // Many of these lie exactly between two 17 digit numbers.
            values.push((bits >> 11) as f64 / 8.0);
            values.push((bits >> 40) as f64 / 1024.0);
        }
        for x in values.into_iter().filter(|x| x.is_finite()) {
            let written = text(Owned::number(x).node()).unwrap();
            assert_eq!(written, crt_format(x), "bits {:x}", x.to_bits());
            assert_eq!(read(&written).unwrap().node().item().number, x);
        }
        assert_eq!(text(Owned::number(-0.0).node()).unwrap(), b"0");
        assert!(text(Owned::number(f64::NAN).node()).is_none());
        assert!(text(Owned::number(f64::INFINITY).node()).is_none());
    }

    #[test]
    fn number_values_match_the_windows_runtime() {
        let mut seed = 0xd1b54a32d192ed03;
        let mut tokens = [
            "-0",
            "0e999",
            "-1e-999",
            "5e-324",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "2.2250738585072011e-308",
            "1.7976931348623157e308",
            "9007199254740993",
            "9007199254740993.0000000000000000000000000000000001",
            "1E+2",
        ]
        .map(String::from)
        .to_vec();
        for _ in 0..50_000 {
            let (a, b) = (random(&mut seed), random(&mut seed));
            let exponent = (a % 640) as i32 - 330;
            tokens.push(format!("{}.{b}e{exponent}", a % 10));
            tokens.push(format!("{}.{}", a >> 32, b >> 44));
        }
        for token in tokens {
            let expected = CString::new(token.as_str()).unwrap();
            let expected = unsafe { strtod(expected.as_ptr(), null_mut()) };
            let Some(root) = read(token.as_bytes()) else {
                assert!(expected.is_infinite(), "{token}");
                continue;
            };
            let x = root.node().item().number;
            assert_eq!(x.to_bits(), expected.to_bits(), "{token}");
            assert_eq!(text(root.node()).unwrap(), token.as_bytes());
        }
    }

    #[test]
    fn number_grammar_is_strict() {
        let longest = "1".repeat(128);
        for good in ["-0.50E+03", "10", "0.0", &longest] {
            assert_eq!(round_trip(good.as_bytes()).unwrap(), good.as_bytes());
        }
        let long = "1".repeat(129);
        for bad in [
            "01", "-", "+1", ".5", "1.", "1e", "1e+", "1e400", "-1e400", "NaN", "inf", "0x1",
            "--1", &long,
        ] {
            assert!(read(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn strings_decode_and_encode() {
        for (input, output) in [
            (r#""plain""#, r#""plain""#),
            (r#""""#, r#""""#),
            (r#""\"\\\/""#, r#""\"\\/""#),
            (r#""a\b\f\n\r\tz""#, r#""a\u0008\u000c\u000a\u000d\u0009z""#),
            (r#""\u00e9\u20AC""#, "\"\u{e9}\u{20ac}\""),
            (r#""\ud83c\udfe0""#, "\"\u{1f3e0}\""),
            ("\"\u{1f3e0}\\n\"", "\"\u{1f3e0}\\u000a\""),
        ] {
            let result = round_trip(input.as_bytes()).unwrap();
            assert_eq!(result, output.as_bytes(), "{input}");
        }
        for bad in [
            r#"""#,
            r#""\"#,
            r#""\x""#,
            r#""\u12"#,
            r#""\u12g4""#,
            r#""\u0000""#,
            r#""\ud800""#,
            r#""\ud800\u0041""#,
            r#""\udc00""#,
            "\"a\nb\"",
            "\"a\0b\"",
        ] {
            assert!(read(bad.as_bytes()).is_none(), "{bad}");
        }
        assert!(read(b"\"\xff\"").is_none());
        assert!(text(Owned::string(Some(b"\xc3")).node()).is_none());
        assert!(text(Owned::string(None).node()).is_none());
    }

    #[test]
    fn structure_is_strict() {
        let input =
            b"\xef\xbb\xbf \t{ \"b\" : [ ] , \"a\" : [ 1 , { } , null , true , false ] }\r\n";
        let output = br#"{"b":[],"a":[1,{},null,true,false]}"#;
        assert_eq!(round_trip(input).unwrap(), output);
        for bad in [
            "",
            " ",
            "[",
            "[1",
            "[1,]",
            "[,1]",
            "[1 2]",
            "[]]",
            "[] []",
            "{",
            "{,}",
            "{a:1}",
            r#"{"a"}"#,
            r#"{"a":}"#,
            r#"{"a":1,}"#,
            r#"{"a":1,"a":2}"#,
            r#"{"a":[1,{"b":[2,"c""#,
            "tru",
            "nul",
            "True",
        ] {
            assert!(read(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn limits_apply_at_their_exact_boundaries() {
        let nested = |n: usize| ["[".repeat(n), "]".repeat(n)].concat();
        assert!(round_trip(nested(DEPTH_LIMIT + 1).as_bytes()).is_some());
        assert!(read(nested(DEPTH_LIMIT + 2).as_bytes()).is_none());

        let object = |names: Vec<usize>| {
            let fields: Vec<_> = names.iter().map(|i| format!("\"k{i}\":0")).collect();
            format!("{{{}}}", fields.join(","))
        };
        let full = object((0..MEMBER_LIMIT).collect());
        assert_eq!(round_trip(full.as_bytes()).unwrap(), full.as_bytes());
        assert!(read(object((0..=MEMBER_LIMIT).collect()).as_bytes()).is_none());
        // Find duplicates on both sides of the switch to sorting.
        for n in [2, SMALL_OBJECT, SMALL_OBJECT + 1, SMALL_OBJECT + 2, 500] {
            assert!(read(object((0..n).collect()).as_bytes()).is_some());
            let repeated = object((0..n - 1).chain([0]).collect());
            assert!(read(repeated.as_bytes()).is_none(), "{n}");
        }

        let list = |n: usize| format!("[{}]", vec!["0"; n].join(","));
        assert!(round_trip(list(VALUE_LIMIT - 1).as_bytes()).is_some());
        assert!(read(list(VALUE_LIMIT).as_bytes()).is_none());

        let mut writer = Writer::new();
        assert!(writer.append(&vec![b' '; BYTE_LIMIT]).is_some());
        assert!(writer.append(b" ").is_none());
        assert_eq!(writer.out.capacity, BYTE_LIMIT + 1);
    }

    #[test]
    fn unassigned_supplier_applies_to_one_field() {
        let input = br#"{"supplier":"\u0000none"}"#;
        let root = read(input).unwrap();
        let field = root.node().get(c"supplier".into()).unwrap();
        assert!(field.value() == Some(c"#none".into()));
        assert_eq!(text(root.node()).unwrap(), input);
        assert!(read(br#"{"maker":"\u0000none"}"#).is_none());
        assert!(read(br#"["\u0000none"]"#).is_none());
        let other = br##"{"maker":"#none"}"##;
        assert_eq!(round_trip(other).unwrap(), other);
    }

    #[test]
    fn edits_accept_names_from_the_tree_they_change() {
        unsafe {
            let root = read(br#"{"a":"b","b":2}"#).unwrap();
            let j = root.0.as_ptr();
            let a = get(j, name(c"a"));
            setnum(j, (*a).value, 5.0);
            assert_eq!(text(root.node()).unwrap(), br#"{"a":"b","b":5}"#);
            // Both arguments belong to the child which this replaces.
            setstr(j, (*a).key, (*a).value);
            setbool(j, (*get(j, name(c"b"))).key, true);
            assert_eq!(text(root.node()).unwrap(), br#"{"a":"b","b":true}"#);
            let a = get(j, name(c"a"));
            assert_eq!(put(j, (*a).key, a), a);
            unset(j, (*a).key);
            unset(j, name(c"missing"));
            remove_at(j, 1);
            remove_at(j, -1);
            assert_eq!(text(root.node()).unwrap(), br#"{"b":true}"#);
        }
    }

    #[test]
    fn lists_grow_shrink_and_reject_unnamed_fields() {
        unsafe {
            let root = Owned::new(ARRAY);
            let a = root.0.as_ptr();
            for i in 0..9 {
                push_number(a, f64::from(i));
            }
            assert_eq!(((*a).n, (*a).cap), (9, 16));
            remove_at(a, 0);
            remove_at(a, 7);
            remove_at(a, 7);
            assert_eq!(text(root.node()).unwrap(), b"[1,2,3,4,5,6,7]");
            let object = Owned::new(OBJECT);
            assert!(push(object.0.as_ptr(), node(NIL)).is_null());
            assert!(push(null_mut(), node(NIL)).is_null());
            assert!(push(a, null_mut()).is_null());
            assert_eq!(object.node().slots().len(), 0);
        }
    }

    #[test]
    fn publishing_a_draft_preserves_the_parent_slot_and_its_key() {
        let mut root = read(br#"{"old":{"a":1},"copy":{"b":2}}"#).unwrap();
        let original = root.view().field(c"old");
        let identity = original.as_ptr();
        let key = original.0.unwrap().item().key;
        let mut draft = root.view().field(c"copy").duplicate().unwrap();
        draft.edit().set_number(c"b", 3.);
        assert!(root.edit().field(c"old").replace_contents(draft));
        let published = root.view().field(c"old");
        assert_eq!(published.as_ptr(), identity);
        assert_eq!(published.0.unwrap().item().key, key);
        assert!(published.field(c"a").is_null());
        assert_eq!(published.num(c"b"), 3.);
        assert_eq!(root.view().field(c"copy").num(c"b"), 2.);
        assert!(!root
            .edit()
            .field(c"absent")
            .replace_contents(Owned::empty_object()));
        assert_eq!(root.view().count(), 2);
    }

    #[test]
    fn empty_slots_survive_copies_but_not_encoding() {
        unsafe {
            let root = read(br#"[{"id":"a"},{"id":"b"},{}]"#).unwrap();
            let a = root.0.as_ptr();
            let slots = (*a).child;
            assert_eq!(find_id(a, name(c"b")), *slots.add(1));
            assert_eq!(find_id(a, name(c"")), *slots.add(2));
            assert!(find_id(a, name(c"c")).is_null());
            drop(slots.replace(null_mut()));
            assert_eq!(find_id(a, name(c"b")), *slots.add(1));
            let twin = root.node().duplicate();
            assert_eq!(twin.node().slots().len(), 3);
            assert!(twin.node().children().next().unwrap().is_none());
            assert!(text(twin.node()).is_none());
            remove_at(a, 0);
            assert_eq!((*a).n, 3);
        }
    }

    #[test]
    fn paths_create_and_remove_fields() {
        unsafe {
            let root = read(br#"{"a":{"b":{"c":1}},"n":null,"x":3}"#).unwrap();
            let j = root.0.as_ptr();
            assert_eq!((*property(j, name(c"a.b.c"))).number, 1.0);
            let long = CString::new("k".repeat(128) + ".c").unwrap();
            for path in [c"a.q.c", c".a", c"a..b", c"x.c", c"a.", c"", &long] {
                assert!(property(j, name(path)).is_null(), "{path:?}");
            }
            assert!(property(null_mut(), name(c"a")).is_null());
            assert!(property(j, null_mut()).is_null());
            assert!(assign_property(j, name(c"n.p.q"), node(NIL)));
            assert!(assign_property(j, name(c"a.b.c"), null_mut()));
            for path in [c"x.c", c".c", &long] {
                assert!(!assign_property(j, name(path), node(NIL)));
                assert!(!assign_property(j, name(path), null_mut()));
            }
            let expected = br#"{"a":{"b":{}},"n":{"p":{"q":null}},"x":3}"#;
            assert_eq!(text(root.node()).unwrap(), expected);
        }
    }

    #[test]
    fn merge_fields_combines_nested_objects() {
        let dst = read(br#"{"a":{"x":1,"y":2},"b":1}"#).unwrap();
        let src = read(br#"{"a":{"y":3.50},"b":{"c":1},"d":[2]}"#).unwrap();
        unsafe { merge_fields(dst.0.as_ptr(), src.0.as_ptr()) };
        let expected = br#"{"a":{"x":1,"y":3.50},"b":{"c":1},"d":[2]}"#;
        assert_eq!(text(dst.node()).unwrap(), expected);
    }

    #[test]
    fn merge_can_replace_the_source_or_write_inside_it() {
        let parent = read(br#"{"nested":{"nested":0,"after":3}}"#).unwrap();
        let root = parent.0.as_ptr();
        unsafe { merge_fields(root, get(root, name(c"nested"))) };
        assert_eq!(text(parent.node()).unwrap(), br#"{"nested":0,"after":3}"#);
        let parent = read(br#"{"nested":{},"after":2}"#).unwrap();
        let root = parent.0.as_ptr();
        unsafe { merge_fields(get(root, name(c"nested")), root) };
        assert_eq!(
            text(parent.node()).unwrap(),
            br#"{"nested":{"nested":{},"after":2},"after":2}"#
        );
    }

    #[test]
    fn exchanging_children_transfers_ownership_only_within_array_bounds() {
        let mut list = Owned::from_bytes(br#"[{"x":1},{"x":2}]"#).unwrap();
        for index in [-1, 2, i32::MAX] {
            assert!(list.edit().exchange(index, Owned::empty_array()).is_none());
        }
        let original = list.edit().exchange(0, Owned::empty_object()).unwrap();
        assert_eq!(list.view().at(1).num(c"x"), 2.);
        assert!(list.edit().append_owned(Owned::empty_object()));
        assert_eq!(list.view().count(), 3);
        assert!(!list.edit().at(0).append_owned(Owned::empty_array()));
        assert!(list
            .edit()
            .at(0)
            .exchange(0, Owned::empty_array())
            .is_none());
        std::mem::drop(list);
        assert_eq!(original.view().num(c"x"), 1.);
    }

    #[test]
    fn child_edits_preserve_siblings_and_ignore_missing_targets() {
        let root = read(br#"{"rows":[{"n":2},{"n":3}]}"#).unwrap();
        let mut plan = unsafe { PlanEdit::from_raw(root.0.as_ptr()) };
        let mut rows = plan.field(c"rows");
        rows.at(-1).set_number(c"n", 0.0);
        rows.at(0).default_number(c"n", 10.0);
        rows.at(1).set_number(c"n", 5.0);
        rows.remove(2);
        assert_eq!(
            rows.view()
                .children()
                .map(|r| r.num(c"n"))
                .collect::<Vec<_>>(),
            [2.0, 5.0]
        );
    }

    #[test]
    fn trimming_keeps_the_same_allocation() {
        unsafe {
            for (input, output) in [
                (c" \t a b \r\n", c"a b"),
                (c"ab", c"ab"),
                (c" \n ", c""),
                (c"", c""),
                (c"\x0c ", c"\x0c"),
            ] {
                let root = Owned::new(OBJECT);
                let j = root.0.as_ptr();
                setstr(j, name(c"s"), name(input));
                let value = (*get(j, name(c"s"))).value;
                assert_eq!(trim_field(j, name(c"s")), value);
                assert_eq!(CStr::from_ptr(value), output);
            }
            assert_eq!(CStr::from_ptr(trim_field(null_mut(), name(c"s"))), c"");
        }
    }

    #[test]
    fn plan_views_preserve_missing_fields_and_array_bounds() {
        let root = read(br#"{"wall":[{"label":"Front","width":6,"door":false}]}"#).unwrap();
        let plan = PlanRef(Some(root.node()));
        let walls = plan.field(c"wall");
        assert_eq!(walls.count(), 1);
        assert_eq!(walls.child_index(raw(walls.at(0).0)), Some(0));
        assert_eq!(walls.child_index(raw(plan.0)), None);
        assert_eq!(walls.child_index(null_mut()), None);
        assert!(walls.at(-1).is_null() && walls.at(1).is_null());
        let w = walls.at(0);
        assert!(w.is(c"label", c"Front"));
        assert!(w.is(c"missing", c""));
        assert!(!w.option(c"door", true));
        assert_eq!(w.num(c"width"), 6.0);
        assert_eq!(w.number(c"label", 42.0), 42.0);
        assert!(!plan.settings().flag(c"outside"));
    }

    #[test]
    fn stamps_follow_values_rather_than_spellings() {
        let stamp = |s: &[u8]| stamp(0, Some(read(s).unwrap().node()));
        assert_eq!(stamp(br#"{"a":[1.0,"x"]}"#), stamp(br#"{"a":[1,"x"]}"#));
        assert_ne!(stamp(br#"{"a":1}"#), stamp(br#"{"b":1}"#));
        assert_ne!(stamp(br#"["ab","c"]"#), stamp(br#"["a","bc"]"#));
        assert_ne!(stamp(b"[]"), stamp(b"{}"));
    }
}
