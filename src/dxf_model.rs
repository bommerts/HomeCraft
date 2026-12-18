//! Convert a decoded CAD drawing into a grouped drawing, editable CAD objects
//! or survey data. The reader's file and the option trees are borrowed through
//! checked views, every working buffer is an owned vector, and output trees are
//! only edited through `Out`, which ties each edit to an exclusive borrow.
use crate::dxf::bulge_arc;
use crate::*;
use core::cmp::Ordering;
use core::ffi::CStr;
use core::mem::ManuallyDrop;
use core::ops::{Deref, Range};
use core::ptr::NonNull;
use std::ffi::CString;

const PI: f64 = 3.141592653589793;
const SKIP: i32 = 0;
const STORE: i32 = 1;
const PERIMETER: i32 = 2;
const ELEVATION: i32 = 3;

/// A pointer for native functions that only read the text.
fn cptr(s: &CStr) -> *mut i8 {
    s.as_ptr().cast_mut()
}

/// A list index for a native index. Negative values never match an entry.
fn slot(i: i32) -> usize {
    usize::try_from(i).unwrap_or(usize::MAX)
}

/// `n` items at `p`, or none for a null pointer or a count below one.
///
/// # Safety
/// A non-null `p` must point to `n` initialized items that stay unchanged
/// for `'a`.
unsafe fn raw_slice<'a, T>(p: *const T, n: i32) -> &'a [T] {
    match usize::try_from(n) {
        // SAFETY: guaranteed by the caller.
        Ok(n) if n > 0 && !p.is_null() => unsafe { core::slice::from_raw_parts(p, n) },
        _ => &[],
    }
}

/// Terminated text, or None for a null pointer.
///
/// # Safety
/// A non-null `s` must be terminated text that stays unchanged for `'a`.
unsafe fn raw_text<'a>(s: *const i8) -> Option<&'a CStr> {
    // SAFETY: guaranteed by the caller.
    (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) })
}

/// Text from a fixed native buffer, ending at the first NUL or the buffer end.
fn buffer_text(buffer: &[u8]) -> &[u8] {
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    &buffer[..end]
}

/// Owned terminated text of at most `limit` bytes, cut like `snprintf`.
fn limited_text(mut bytes: Vec<u8>, limit: usize) -> CString {
    if let Some(end) = bytes.iter().position(|&b| b == 0) {
        bytes.truncate(end);
    }
    bytes.truncate(limit);
    CString::new(bytes).unwrap_or_default()
}

/// Segments that keep a flattened arc within 7.5 degrees per step.
fn arc_steps(sweep: f64) -> i32 {
    (sweep.abs() * 24.0 / PI).ceil().max(2.0) as i32
}

fn round3(x: f64) -> f64 {
    (x * 1000.0 + 0.5).floor() / 1000.0
}

fn round5(x: f64) -> f64 {
    (x * 100000.0 + 0.5).floor() / 100000.0
}

fn endpoint(p: V, tol: f64) -> V {
    if tol > 0.0 {
        v((p.x / tol + 0.5).floor(), (p.y / tol + 0.5).floor())
    } else {
        p
    }
}

fn equal_v(a: V, b: V) -> bool {
    a.x == b.x && a.y == b.y
}

/// Numeric order that stays total when a coordinate is not a number, so a
/// sort can never fail. Ordinary values compare exactly as `<` and `==` do.
fn order(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b)
        .unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

/* Borrowed input */

/// One item of a drawing with its vertices.
#[derive(Clone, Copy)]
struct Item<'a> {
    e: &'a DxfItem,
    vertices: &'a [DxfVertex],
}

impl Deref for Item<'_> {
    type Target = DxfItem;

    fn deref(&self) -> &DxfItem {
        self.e
    }
}

impl<'a> Item<'a> {
    fn len(self) -> i32 {
        self.vertices.len() as i32
    }

    /// Vertex `i`, wrapping past the end for the closing edge.
    fn at(self, i: i32) -> DxfVertex {
        self.vertices[i.rem_euclid(self.len()) as usize]
    }

    fn dash(self) -> &'a CStr {
        // SAFETY: guaranteed by `Source::from_raw`.
        unsafe { raw_text(self.e.dash) }.unwrap_or(c"")
    }

    fn label(self) -> Option<&'a CStr> {
        // SAFETY: guaranteed by `Source::from_raw`.
        unsafe { raw_text(self.e.label) }
    }
}

/// A decoded drawing borrowed for one conversion.
#[derive(Clone, Copy)]
struct Source<'a> {
    file: &'a DxfFile,
    items: &'a [DxfItem],
    layers: PlanRef<'a>,
}

impl<'a> Source<'a> {
    /// # Safety
    /// `file` must be null or a drawing from the DXF reader. The drawing,
    /// its items, vertices, text and layer list must stay live and unchanged
    /// for `'a`.
    unsafe fn from_raw(file: *mut DxfFile) -> Option<Self> {
        // SAFETY: guaranteed by the caller.
        let file = unsafe { file.as_ref() }?;
        Some(Self {
            file,
            // SAFETY: the reader stores `count` items at `items`.
            items: unsafe { raw_slice(file.items, file.count) },
            // SAFETY: the layer list lives as long as the file.
            layers: unsafe { PlanRef::from_raw(file.layers) },
        })
    }

    fn raw(self) -> *mut DxfFile {
        (self.file as *const DxfFile).cast_mut()
    }

    fn len(self) -> usize {
        self.items.len()
    }

    fn item(self, i: usize) -> Item<'a> {
        let e = &self.items[i];
        // SAFETY: guaranteed by `from_raw`: each item owns `n` vertices.
        let vertices = unsafe { raw_slice(e.v, e.n) };
        Item { e, vertices }
    }

    fn items(self) -> impl Iterator<Item = Item<'a>> {
        (0..self.len()).map(move |i| self.item(i))
    }

    fn layer(self, index: i32) -> PlanRef<'a> {
        self.layers.at(index)
    }

    /// An independent copy of layer `index`.
    fn copy_layer(self, index: i32) -> Option<Doc> {
        // SAFETY: guaranteed by `from_raw`. `copy` only reads the layer.
        unsafe { Doc::from_raw(copy(at(self.file.layers, index))) }
    }
}

/// Scale and name of a drawing unit.
///
/// # Safety
/// `unit` must point to an entry of the reader's unit table.
unsafe fn unit_of(unit: *mut DxfUnit) -> (f64, &'static CStr) {
    // SAFETY: guaranteed by the caller. The table names are static text.
    unsafe {
        let unit = *unit;
        (unit.scale, raw_text(unit.id).unwrap_or(c""))
    }
}

/* Output trees */

// Child edits borrow their parent. Replacing or removing a field while
// a child edit is live is rejected by the compiler.
type Out<'a> = PlanEdit<'a>;

impl Out<'_> {
    fn len(&self) -> i32 {
        self.view().count()
    }

    fn set_str(&mut self, key: &CStr, value: Option<&CStr>) {
        // SAFETY: setstr copies both strings, and put ignores a null node.
        unsafe { setstr(self.as_mut_ptr(), cptr(key), value.map_or(null_mut(), cptr)) }
    }

    fn set_num(&mut self, key: &CStr, x: f64) {
        // SAFETY: setnum copies the key, and put ignores a null node.
        unsafe { setnum(self.as_mut_ptr(), cptr(key), x) }
    }

    fn set_xy(&mut self, p: V) {
        self.set_num(c"x", p.x);
        self.set_num(c"y", p.y);
    }

    fn set_pt(&mut self, key: &CStr, p: V) {
        // SAFETY: setpt copies the key into this exclusively edited node.
        unsafe { setpt(self.as_mut_ptr(), cptr(key), p) }
    }

    fn set_rgb(&mut self, key: &CStr, rgb: u32) {
        let hex = CString::new(format!("#{:06x}", rgb & 0xFF_FFFF)).unwrap_or_default();
        self.set_text(key, &hex);
    }

    /// Replace field `key` with an empty list and return it.
    fn array(&mut self, key: &CStr) -> Out<'_> {
        // SAFETY: the new list is a child of this node, so it shares its borrow.
        unsafe { Out::from_raw(put(self.as_mut_ptr(), cptr(key), node(ARRAY))) }
    }

    fn ensure_array(&mut self, key: &CStr) -> Out<'_> {
        // SAFETY: the list is a child of this node, so it shares its borrow.
        unsafe { Out::from_raw(ensure(self.as_mut_ptr(), cptr(key), ARRAY)) }
    }

    fn push_num(&mut self, x: f64) {
        // SAFETY: push_number ignores anything but a live list.
        unsafe { push_number(self.as_mut_ptr(), x) }
    }

    fn push_point(&mut self, p: V) {
        self.push(Doc::point(p));
    }

    fn push_text(&mut self, s: &CStr) {
        // SAFETY: string_value copies the text and push takes the new node.
        unsafe { push(self.as_mut_ptr(), string_value(cptr(s))) };
    }

    fn push(&mut self, child: Doc) {
        // SAFETY: push takes ownership of the separate tree, even on failure.
        unsafe { push(self.as_mut_ptr(), child.into_raw()) };
    }

    fn put(&mut self, key: &CStr, child: Doc) {
        // SAFETY: put copies the key and takes ownership of the separate tree.
        unsafe { put(self.as_mut_ptr(), cptr(key), child.into_raw()) };
    }

    /// Add an object with a new id to list `collection`.
    fn create(&mut self, collection: &CStr, level: Option<&CStr>) -> Out<'_> {
        if self.view().is_null() {
            return unsafe { Out::from_raw(null_mut()) };
        }
        let level = level.map_or(null_mut(), cptr);
        // SAFETY: create copies both names, and the new object is a child of
        // this node.
        unsafe { Out::from_raw(create(self.as_mut_ptr(), cptr(collection), level)) }
    }

    fn duplicate(&mut self) -> Option<Doc> {
        // SAFETY: copy only reads this live node or returns null.
        unsafe { Doc::from_raw(copy(self.as_mut_ptr())) }
    }

    /// Detach every entry and return them, leaving this list empty.
    fn take_children(&mut self) -> Vec<Doc> {
        // SAFETY: the node is null or live and exclusively ours. A live
        // editable node owns the first `n` child slots. Clearing the count
        // hands each child over without freeing it.
        unsafe {
            let Some(j) = self.as_mut_ptr().as_mut().filter(|j| j.cap >= 0) else {
                return Vec::new();
            };
            let taken = raw_slice(j.child, j.n)
                .iter()
                .filter_map(|&c| Doc::from_raw(c))
                .collect();
            j.n = 0;
            taken
        }
    }
}

/// A detached tree this module owns. Dropping it releases the tree.
struct Doc(NonNull<Json>);

impl Doc {
    fn new(kind: i32) -> Self {
        Self(NonNull::new(node(kind)).expect("node allocation aborts on failure"))
    }

    fn point(p: V) -> Self {
        let mut o = Self::new(OBJECT);
        o.edit().set_xy(p);
        o
    }

    /// # Safety
    /// `j` must be null or a live, editable tree with no other owner.
    unsafe fn from_raw(j: *mut Json) -> Option<Self> {
        NonNull::new(j).map(Self)
    }

    fn edit(&mut self) -> Out<'_> {
        // SAFETY: we own the tree, and the exclusive borrow stops other use.
        unsafe { Out::from_raw(self.0.as_ptr()) }
    }

    fn view(&self) -> PlanRef<'_> {
        // SAFETY: the shared borrow stops edits while the view is in use.
        unsafe { PlanRef::from_raw(self.0.as_ptr()) }
    }

    /// The address for a native call, which must not outlive this owner.
    fn as_ptr(&self) -> *mut Json {
        self.0.as_ptr()
    }

    /// Entry `i` of list `key`, read like the native accessors: the number
    /// field of whatever node is there, or zero for a missing entry.
    fn number_at(&self, key: &CStr, i: i32) -> f64 {
        // SAFETY: we own the tree and the shared borrow stops edits. `get`
        // and `at` return null or live nodes.
        unsafe {
            at(get(self.as_ptr(), cptr(key)), i)
                .as_ref()
                .map_or(0.0, |j| j.number)
        }
    }

    fn into_raw(self) -> *mut Json {
        ManuallyDrop::new(self).0.as_ptr()
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: we are the only owner of this tree.
        unsafe { crate::drop(self.0.as_ptr()) }
    }
}

/* Joining runs of points */

/// One run of points to join with runs that share its end points.
struct Piece {
    shape: Option<Doc>,
    span: Range<usize>,
    index: i32,
    link: [usize; 2],
    used: bool,
}

impl Piece {
    fn new(shape: Option<Doc>, span: Range<usize>, index: i32) -> Self {
        Self {
            shape,
            span,
            index,
            link: [0; 2],
            used: false,
        }
    }
}

#[derive(Clone, Copy)]
struct RunEnd {
    p: V,
    i: usize,
    side: usize,
    next: usize,
}

#[derive(Clone, Copy)]
struct RunGroup {
    start: usize,
    n: usize,
    order: i32,
}

fn by_end(x: &RunEnd, y: &RunEnd) -> Ordering {
    order(x.p.x, y.p.x)
        .then_with(|| order(x.p.y, y.p.y))
        .then(x.i.cmp(&y.i))
        .then(x.side.cmp(&y.side))
}

/// Shapes with the same layer, color, dash and weight may join.
fn style_order(a: PlanRef, b: PlanRef) -> Ordering {
    (a.num(c"l") as i32)
        .cmp(&(b.num(c"l") as i32))
        .then_with(|| a.text(c"c").cmp(b.text(c"c")))
        .then_with(|| a.text(c"dash").cmp(b.text(c"dash")))
        .then_with(|| (a.number(c"lw", -1.0) as i32).cmp(&(b.number(c"lw", -1.0) as i32)))
}

fn piece_style(x: &Piece, y: &Piece) -> Ordering {
    match (&x.shape, &y.shape) {
        (Some(a), Some(b)) => style_order(a.view(), b.view()),
        _ => Ordering::Equal,
    }
}

/// Follow matching ends from end `from`, appending each joined run.
fn extend_run(
    parts: &mut [Piece],
    ends: &mut [RunEnd],
    points: &[V],
    mut from: usize,
    run: &mut Vec<V>,
) {
    let n = ends.len();
    loop {
        let mut k = ends[from].next;
        while k < n && equal_v(ends[from].p, ends[k].p) && parts[ends[k].i].used {
            k += 1;
        }
        ends[from].next = k;
        if k >= n || !equal_v(ends[from].p, ends[k].p) {
            return;
        }
        let hit = &mut parts[ends[k].i];
        hit.used = true;
        let back = ends[k].side != 0;
        let pts = &points[hit.span.clone()];
        if back {
            run.extend(pts[..pts.len() - 1].iter().rev());
        } else {
            run.extend_from_slice(&pts[1..]);
        }
        from = hit.link[usize::from(!back)];
    }
}

/// Join runs whose ends meet into longer runs. Each piece needs at least two
/// points in `points`. With a tolerance, ends snap to that grid and all pieces
/// may join; without one only pieces of the same style join. `emit` receives
/// the first shape of each run, its points and whether it closes.
fn join_pieces(
    p: &mut [Piece],
    points: &[V],
    tolerance: f64,
    mut emit: impl FnMut(Option<Doc>, &[V], bool),
) {
    if p.is_empty() {
        return;
    }
    let terrain = tolerance > 0.0;
    if !terrain {
        p.sort_by(|x, y| piece_style(x, y).then(x.index.cmp(&y.index)));
    }
    let mut total = 0;
    let mut groups: Vec<RunGroup> = Vec::new();
    for i in 0..p.len() {
        total += p[i].span.len();
        if i == 0 || (!terrain && piece_style(&p[i - 1], &p[i]).is_ne()) {
            groups.push(RunGroup {
                start: i,
                n: 0,
                order: p[i].index,
            });
        }
        if let Some(group) = groups.last_mut() {
            group.n += 1;
        }
    }
    groups.sort_by_key(|g| g.order);
    let mut ends: Vec<RunEnd> = Vec::with_capacity(p.len() * 2);
    let mut run: Vec<V> = Vec::with_capacity(total);
    for g in &groups {
        let parts = &mut p[g.start..g.start + g.n];
        ends.clear();
        for (i, part) in parts.iter().enumerate() {
            let pts = &points[part.span.clone()];
            for (side, &q) in [pts[0], pts[pts.len() - 1]].iter().enumerate() {
                ends.push(RunEnd {
                    p: endpoint(q, tolerance),
                    i,
                    side,
                    next: 0,
                });
            }
        }
        ends.sort_by(by_end);
        let mut start = 0;
        for i in 0..ends.len() {
            if i == 0 || !equal_v(ends[i].p, ends[i - 1].p) {
                start = i;
            }
            ends[i].next = start;
            parts[ends[i].i].link[ends[i].side] = start;
        }
        for i in 0..parts.len() {
            if parts[i].used {
                continue;
            }
            parts[i].used = true;
            run.clear();
            run.extend_from_slice(&points[parts[i].span.clone()]);
            extend_run(parts, &mut ends, points, parts[i].link[1], &mut run);
            run.reverse();
            extend_run(parts, &mut ends, points, parts[i].link[0], &mut run);
            if !terrain {
                run.reverse();
            }
            let last = run.len() - 1;
            let closed = run.len() > 3
                && equal_v(endpoint(run[0], tolerance), endpoint(run[last], tolerance));
            emit(
                parts[i].shape.take(),
                &run[..run.len() - usize::from(closed)],
                closed,
            );
        }
    }
    for piece in p.iter_mut() {
        piece.shape = None;
    }
}

/// Join open two point lines of the same style into polylines.
fn chain_lines(mut a: Out) {
    let entries = a.take_children();
    let mut lines: Vec<Piece> = Vec::with_capacity(entries.len());
    let mut points: Vec<V> = Vec::with_capacity(entries.len() * 2);
    for (i, o) in entries.into_iter().enumerate() {
        let shape = o.view();
        let line = shape.field(c"p").count() == 4
            && shape.num(c"closed") == 0.0
            && shape.num(c"fill") == 0.0
            && shape.field(c"h").is_null();
        if line {
            let start = v(o.number_at(c"p", 0), o.number_at(c"p", 1));
            let end = v(o.number_at(c"p", 2), o.number_at(c"p", 3));
            if !equal_v(start, end) {
                let k = points.len();
                points.extend([start, end]);
                lines.push(Piece::new(Some(o), k..k + 2, i as i32));
                continue;
            }
        }
        a.push(o);
    }
    join_pieces(&mut lines, &points, 0.0, |shape, pts, closed| {
        let Some(mut shape) = shape else {
            return;
        };
        let mut o = shape.edit();
        let mut values = o.array(c"p");
        for p in pts {
            values.push_num(p.x);
            values.push_num(p.y);
        }
        if closed {
            o.set_num(c"closed", 1.0);
        }
        a.push(shape);
    });
}

/* Converting a drawing */

struct Drawing<'a> {
    src: Source<'a>,
    options: PlanRef<'a>,
    /// Output index of each source layer, or -1 when nothing uses it.
    indices: Vec<i32>,
    /// What to do with each item.
    uses: Vec<i32>,
    scale: f64,
    unit_id: &'static CStr,
    ext: Bounds,
    count: i32,
    budget: i32,
    origin: V,
    at: V,
    failed: bool,
}

impl<'a> Drawing<'a> {
    fn new(src: Source<'a>, options: PlanRef<'a>) -> Self {
        let units = options.text(c"units");
        // SAFETY: both functions return an entry of the static unit table.
        // dxf_unit only reads the name and dxf_guess only reads the file.
        let (scale, unit_id) = unsafe {
            unit_of(if units.is_empty() {
                dxf_guess(src.raw())
            } else {
                dxf_unit(cptr(units))
            })
        };
        let hidden = options.field(c"hidden");
        let convert = options.field(c"convert");
        let mode: Vec<i32> = (0..src.layers.count())
            .map(|j| {
                let name = src.layer(j).text(c"name");
                if hidden.children().any(|h| h.as_text() == name) {
                    return SKIP;
                }
                match convert.text(name).to_bytes() {
                    b"perimeter" => PERIMETER,
                    b"elevation" => ELEVATION,
                    _ => STORE,
                }
            })
            .collect();
        let labels = options.option(c"text", true);
        let points = options.option(c"points", true);
        let fills = options.option(c"fills", true);
        let mut job = Self {
            src,
            options,
            indices: vec![-1; mode.len()],
            uses: Vec::with_capacity(src.len()),
            scale,
            unit_id,
            ext: Bounds::default(),
            count: 0,
            budget: 980000,
            origin: V::default(),
            at: V::default(),
            failed: false,
        };
        for e in src.items() {
            let mut use_ = mode.get(slot(e.layer)).copied().unwrap_or(SKIP);
            if use_ != SKIP && !e.skip {
                let convertible =
                    (e.kind == IMPORT_PATH || e.kind == IMPORT_POINT) && !e.fill && !e.hatch;
                if !convertible || use_ == STORE {
                    use_ = STORE;
                    if (e.kind == IMPORT_LABEL && !labels)
                        || (e.kind == IMPORT_POINT && !points)
                        || ((e.fill || e.hatch) && !fills)
                    {
                        use_ = SKIP;
                    }
                }
            } else {
                use_ = SKIP;
            }
            job.uses.push(use_);
            if use_ == SKIP {
                continue;
            }
            // SAFETY: dxf_bounds only reads the item and its vertices, which
            // `Source` guarantees, and grows the local bounds.
            unsafe { dxf_bounds(&mut job.ext, (e.e as *const DxfItem).cast_mut()) };
            if use_ == STORE {
                job.count += 1;
                if let Some(index) = job.indices.get_mut(slot(e.layer)) {
                    *index = 0;
                }
            }
        }
        job.origin = mul(v(job.ext.lo.x, -job.ext.hi.y), scale);
        job.at = job.origin;
        if length(mul(sub(job.ext.hi, job.ext.lo), scale)) > 10000000000.0 {
            job.failed = true;
        }
        job
    }

    fn local_pos(&self, p: V) -> V {
        v(
            (p.x - self.ext.lo.x) * self.scale,
            (self.ext.hi.y - p.y) * self.scale,
        )
    }

    fn packed_pos(&self, p: V) -> V {
        let q = self.local_pos(p);
        v(round3(q.x), round3(q.y))
    }

    fn plan_pos(&mut self, p: V) -> V {
        let q = add(self.at, self.local_pos(p));
        if !(q.x + q.y).is_finite() || q.x.abs() > 10000000.0 || q.y.abs() > 10000000.0 {
            self.failed = true;
        }
        q
    }

    fn charge(&mut self, amount: i32) {
        self.budget -= amount;
        if self.budget < 0 {
            self.failed = true;
        }
    }

    fn pack_shape<'o>(&mut self, out: &'o mut Out<'_>, e: Item, kind: &CStr) -> Out<'o> {
        let l = self.src.layer(e.layer);
        let mut s = out.append_object();
        let index = self.indices.get(slot(e.layer)).copied().unwrap_or(-1);
        s.set_num(c"l", index as f64);
        if e.rgb != crate::scene::parse_color(l.text(c"color").to_bytes(), true).unwrap_or(2039583)
        {
            s.set_rgb(c"c", e.rgb);
        }
        let dash = e.dash();
        if !dash.is_empty() && l.text(c"dash") != dash {
            s.set_text(c"dash", dash);
        }
        if e.weight >= 0 && e.weight as f64 != l.number(c"lw", -1.0) {
            s.set_num(c"lw", e.weight as f64);
        }
        s.set_text(c"t", kind);
        s
    }

    fn pack_arc(&mut self, out: &mut Out, e: Item, c: V, r: f64, end: f64, sweep: f64) {
        let mut o = self.pack_shape(out, e, c"ar");
        o.set_xy(self.packed_pos(c));
        o.set_num(c"r", round3(r * self.scale));
        o.set_num(c"a0", round5(-end));
        o.set_num(c"a1", round5(-end + sweep.abs()));
        self.charge(o.len() + 1);
    }

    fn pack_path(&mut self, out: &mut Out, e: Item, first: i32, end: i32, whole: bool) {
        if end <= first || self.failed {
            return;
        }
        self.charge((end - first + 1) * 2);
        if self.failed {
            return;
        }
        let mut o = self.pack_shape(out, e, c"pl");
        let mut path = o.array(c"p");
        for i in first..=end {
            let p = self.packed_pos(e.at(i).pos);
            path.push_num(p.x);
            path.push_num(p.y);
        }
        if whole && e.closed {
            o.set_num(c"closed", 1.0);
        }
        if e.fill {
            o.set_num(c"fill", 1.0);
        }
        if e.hatch {
            let mut h = o.array(c"h");
            h.push_num(round3(e.angle * 180.0 / PI));
            h.push_num(round3(e.spacing * self.scale));
            self.charge(2);
        }
        self.charge(o.len() + 1);
    }

    fn pack_item(&mut self, out: &mut Out, e: Item) {
        if e.kind == IMPORT_PATH {
            let mut start = 0;
            let n = e.len() - i32::from(!e.closed);
            if !e.fill && !e.hatch {
                let mut i = 0;
                while i < n && !self.failed {
                    let (a, b) = (e.at(i), e.at(i + 1));
                    if let Some((c, radius, _, sweep)) = bulge_arc(a.pos, b.pos, a.bulge) {
                        self.pack_path(out, e, start, i, false);
                        let arm = sub(if sweep < 0.0 { a.pos } else { b.pos }, c);
                        self.pack_arc(out, e, c, radius, arm.y.atan2(arm.x), sweep);
                        start = i + 1;
                    }
                    i += 1;
                }
            }
            let end = if start != 0 { n } else { e.len() - 1 };
            self.pack_path(out, e, start, end, start == 0);
        } else if e.kind == IMPORT_ARC {
            let mut end = (e.angle + e.sweep) % (2.0 * PI);
            if end > 2.0 * PI - 1e-12 {
                end = 0.0;
            }
            self.pack_arc(out, e, e.anchor, e.radius, end, e.sweep);
        } else {
            let kind = match e.kind {
                IMPORT_POINT => c"pt",
                IMPORT_LABEL => c"tx",
                _ => c"ci",
            };
            let mut s = self.pack_shape(out, e, kind);
            s.set_xy(self.packed_pos(e.anchor));
            if e.kind == IMPORT_LABEL {
                s.set_num(c"h", round3(e.height * self.scale));
                s.set_str(c"s", e.label());
                if e.angle != 0.0 {
                    s.set_num(c"r", round5(-e.angle));
                }
                if e.align != 0 {
                    s.set_text(c"ha", if e.align == 1 { c"c" } else { c"r" });
                }
                if e.baseline != 0 {
                    s.set_text(c"va", if e.baseline == 1 { c"m" } else { c"t" });
                }
            } else if e.kind == IMPORT_CIRCLE {
                s.set_num(c"r", round3(e.radius * self.scale));
                if e.fill {
                    s.set_num(c"fill", 1.0);
                }
            }
            self.charge(s.len() + 1);
        }
    }

    /// The grouped drawing, or None when it is too large or invalid.
    fn pack_drawing(&mut self, key: Option<&CStr>, name: Option<&CStr>) -> Option<Doc> {
        if self.failed {
            return None;
        }
        let mut data = Doc::new(OBJECT);
        let mut out = data.edit();
        out.set_num(c"v", 2.0);
        out.set_str(c"id", key);
        out.set_str(c"name", name);
        out.set_text(c"units", self.unit_id);
        let mut layers = out.array(c"layers");
        for j in 0..self.indices.len() {
            if self.indices[j] < 0 {
                continue;
            }
            self.indices[j] = layers.len();
            let l = self.src.layer(j as i32);
            let mut o = layers.append_object();
            o.set_text(c"name", l.text(c"name"));
            o.set_text(c"color", l.text(c"color"));
            if !l.text(c"dash").is_empty() {
                o.set_text(c"dash", l.text(c"dash"));
            }
            if !l.field(c"lw").is_null() {
                o.set_num(c"lw", l.num(c"lw"));
            }
            self.charge(o.len() + 1);
        }
        let mut shapes = out.array(c"shapes");
        let mut i = 0;
        while i < self.src.len() && !self.failed {
            if self.uses[i] == STORE {
                let e = self.src.item(i);
                self.pack_item(&mut shapes, e);
            }
            i += 1;
        }
        if self.failed {
            return None;
        }
        if self.options.option(c"join", true) {
            chain_lines(shapes);
        }
        out.set_num(c"count", self.count as f64);
        let size = mul(sub(self.ext.hi, self.ext.lo), self.scale);
        out.set_num(c"w", round3(size.x));
        out.set_num(c"h", round3(size.y));
        Some(data)
    }
}

/// # Safety
/// `file` must be null or a drawing from the DXF reader. `key` and `name`
/// must be null or terminated text, `options` null or a live tree, and
/// `origin` null or writable.
#[no_mangle]
pub unsafe extern "C" fn dxf_data(
    file: *mut DxfFile,
    key: *mut i8,
    name: *mut i8,
    options: *mut Json,
    origin: *mut V,
) -> *mut Json {
    // SAFETY: guaranteed by the caller for the whole call.
    let Some(src) = (unsafe { Source::from_raw(file) }) else {
        return null_mut();
    };
    let mut job = Drawing::new(src, unsafe { PlanRef::from_raw(options) });
    if let Some(origin) = unsafe { origin.as_mut() } {
        *origin = job.origin;
    }
    let (key, name) = unsafe { (raw_text(key), raw_text(name)) };
    job.pack_drawing(key, name)
        .map_or(null_mut(), Doc::into_raw)
}

/* Survey data */

/// The best site outline seen so far: closed rings beat open runs, then
/// larger areas or longer runs win.
#[derive(Default)]
struct Outline {
    vertices: Vec<V>,
    score: f64,
    closed: bool,
}

impl Outline {
    fn offer(&mut self, pts: &[V], closed: bool) {
        if pts.len() < 3 || (!closed && self.closed) {
            return;
        }
        // SAFETY: ring_area only reads the given points.
        let area = unsafe { ring_area(pts.as_ptr().cast_mut(), pts.len() as i32) }.abs();
        if area <= 1.0 {
            return;
        }
        let score = if closed {
            area
        } else {
            pts.windows(2).fold(0.0, |s, w| s + dist(w[1], w[0]))
        };
        if closed == self.closed && score <= self.score {
            return;
        }
        self.closed = closed;
        self.score = score;
        self.vertices.clear();
        self.vertices.extend_from_slice(pts);
    }
}

fn station_order(a: &DxfVertex, b: &DxfVertex) -> Ordering {
    order(a.pos.x, b.pos.x)
        .then_with(|| order(a.pos.y, b.pos.y))
        .then_with(|| order(a.z, b.z))
}

/// Mesh vertices that repeat a station, compared like the native sort.
fn same_station(a: &DxfVertex, b: &DxfVertex) -> bool {
    a.pos.x == b.pos.x && a.pos.y == b.pos.y && !(a.z > b.z) && !(a.z < b.z)
}

fn site_perimeter_empty() -> bool {
    // SAFETY: the open plan is null or live, and property only reads it.
    unsafe { count(property(plan(), cptr(c"terrain.perimeter"))) == 0 }
}

impl Drawing<'_> {
    fn survey_point(&mut self, t: &mut Out, p: V, z: f64) {
        self.charge(6);
        if self.failed {
            return;
        }
        let height = round3(z * self.scale);
        if height.abs() > 10000000.0 {
            self.failed = true;
        }
        let mut o = t.create(c"points", None);
        o.set_pt(c"p", p);
        o.set_num(c"z", height);
    }

    /// Plan positions along a path, with arcs flattened.
    fn survey_path(&mut self, e: Item) -> Vec<V> {
        let mut pts = Vec::with_capacity(e.vertices.len());
        let mut i = 0;
        while i < e.len() && !self.failed {
            let (a, b) = (e.at(i), e.at(i + 1));
            let arc = if e.closed || i + 1 < e.len() {
                bulge_arc(a.pos, b.pos, a.bulge)
            } else {
                None
            };
            let steps = arc.map_or(1, |(_, _, _, sweep)| arc_steps(sweep));
            self.charge(steps * 3);
            if self.failed {
                break;
            }
            pts.push(self.plan_pos(a.pos));
            if let Some((c, radius, start, sweep)) = arc {
                for j in 1..steps {
                    let turn = start + sweep * j as f64 / steps as f64;
                    pts.push(self.plan_pos(add(c, rotate(v(radius, 0.0), turn))));
                }
            }
            i += 1;
        }
        pts
    }

    fn terrain_data(&mut self) -> Doc {
        let src = self.src;
        let capacity = src
            .items()
            .zip(&self.uses)
            .filter(|(e, &use_)| use_ == ELEVATION && e.mesh)
            .map(|(e, _)| e.vertices.len())
            .sum();
        let mut mesh: Vec<DxfVertex> = Vec::with_capacity(capacity);
        let mut t = Doc::new(OBJECT);
        let mut out = t.edit();
        let mut open: Vec<Piece> = Vec::new();
        let mut open_points: Vec<V> = Vec::new();
        let mut best = Outline::default();
        let mut ext = Bounds::default();
        let mut perimeter = false;
        for i in 0..src.len() {
            if self.failed {
                break;
            }
            let use_ = self.uses[i];
            if use_ != ELEVATION && use_ != PERIMETER {
                continue;
            }
            let e = src.item(i);
            if e.kind == IMPORT_POINT {
                if use_ == ELEVATION {
                    let pos = self.plan_pos(e.anchor);
                    grow(&mut ext, pos);
                    self.survey_point(&mut out, pos, e.z);
                }
                continue;
            }
            if use_ == ELEVATION && e.mesh {
                mesh.extend_from_slice(e.vertices);
                continue;
            }
            let flat = e
                .vertices
                .iter()
                .skip(1)
                .all(|q| !((q.z - e.vertices[0].z).abs() > 1e-9));
            if use_ == ELEVATION && !flat {
                for q in e.vertices {
                    if self.failed {
                        break;
                    }
                    let pos = self.plan_pos(q.pos);
                    grow(&mut ext, pos);
                    self.survey_point(&mut out, pos, q.z);
                }
                continue;
            }
            let pts = self.survey_path(e);
            if self.failed || pts.len() < 2 {
                continue;
            }
            if use_ == PERIMETER {
                perimeter = true;
                if e.closed {
                    best.offer(&pts, true);
                } else {
                    let k = open_points.len();
                    open_points.extend_from_slice(&pts);
                    open.push(Piece::new(None, k..open_points.len(), i as i32));
                }
            } else {
                self.charge(5);
                let z = round3(e.vertices[0].z * self.scale);
                if z.abs() > 10000000.0 {
                    self.failed = true;
                }
                let mut o = out.create(c"lines", None);
                o.array(c"pts");
                o.set_num(c"z", z);
                if e.closed && pts.len() > 2 {
                    o.set_flag(c"closed", true);
                }
                let mut path = o.field(c"pts");
                for &p in &pts {
                    grow(&mut ext, p);
                    path.push_point(p);
                }
            }
        }
        if !self.failed && !mesh.is_empty() {
            mesh.sort_by(station_order);
            for i in 0..mesh.len() {
                if self.failed {
                    break;
                }
                if i != 0 && same_station(&mesh[i - 1], &mesh[i]) {
                    continue;
                }
                let pos = self.plan_pos(mesh[i].pos);
                grow(&mut ext, pos);
                self.survey_point(&mut out, pos, mesh[i].z);
            }
        }
        if !self.failed {
            join_pieces(&mut open, &open_points, 0.5, |_, pts, closed| {
                best.offer(pts, closed)
            });
        }
        if !best.vertices.is_empty() {
            let mut ring = out.array(c"perimeter");
            for p in &best.vertices {
                ring.push_point(v(round3(p.x), round3(p.y)));
            }
        } else if perimeter {
            self.failed = true;
        } else if ext.valid
            && site_perimeter_empty()
            && ext.hi.x - ext.lo.x > 1.0
            && ext.hi.y - ext.lo.y > 1.0
        {
            let mut ring = out.array(c"perimeter");
            let lo = sub(ext.lo, v(12.0, 12.0));
            let hi = add(ext.hi, v(12.0, 12.0));
            for p in [lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)] {
                ring.push_point(p);
            }
        }
        t
    }
}

/// Move every entry of list `key` from `src` to the end of the same list in
/// `dst`.
fn move_items(dst: &mut Out, src: &mut Out, key: &CStr) {
    let mut values = src.field(key);
    if values.len() != 0 {
        let mut list = dst.ensure_array(key);
        for item in values.take_children() {
            list.push(item);
        }
    }
}

/// # Safety
/// The open plan must be live, and nothing else may edit it during the call.
unsafe fn apply_survey(t: &mut Doc) {
    if t.view().count() == 0 {
        return;
    }
    // SAFETY: the terrain belongs to the open plan, guaranteed by the caller.
    let mut terrain = unsafe { Out::from_raw(terrain_edit()) };
    let mut survey = t.edit();
    if let Some(perimeter) = survey.field(c"perimeter").duplicate() {
        terrain.put(c"perimeter", perimeter);
    }
    move_items(&mut terrain, &mut survey, c"points");
    move_items(&mut terrain, &mut survey, c"lines");
}

/* Editable CAD objects */

struct Editable<'j, 'a, 's> {
    job: &'j mut Drawing<'a>,
    staged: Out<'s>,
    level: &'s CStr,
    objects: i32,
    vertices: i32,
}

impl<'a, 's> Editable<'_, 'a, 's> {
    fn make_shape(
        &mut self,
        e: Item,
        kind: &CStr,
        vertices: i32,
    ) -> Option<(Out<'_>, &mut Drawing<'a>)> {
        if vertices > 65536
            || {
                self.objects += 1;
                self.objects > 10000
            }
            || {
                self.vertices += vertices;
                self.vertices > 100000
            }
        {
            self.job.failed = true;
            return None;
        }
        self.job.charge(16 + vertices * 3);
        let label = kind == c"text";
        let collection = if label { c"annotations" } else { c"cadShapes" };
        let mut o = self.staged.create(collection, Some(self.level));
        let l = self.job.src.layer(e.layer);
        let name = l.text(c"name");
        let key = self.job.options.field(c"layerMap").text(name);
        o.set_text(c"kind", kind);
        o.set_text(c"layer", if key.is_empty() { c"cad-import" } else { key });
        o.set_text(c"dxfLayer", name);
        o.set_rgb(c"color", e.rgb);
        if !label {
            o.array(c"pts");
            let dash = if e.dash().is_empty() {
                l.text(c"dash")
            } else {
                e.dash()
            };
            if !dash.is_empty() {
                o.set_text(c"dash", if dash == c"dot" { c"dotted" } else { dash });
            }
            let weight = if e.weight >= 0 {
                e.weight as f64
            } else {
                l.number(c"lw", -1.0)
            };
            if weight >= 0.0 {
                o.set_num(c"weight", clamp(weight / 25.0, 0.25, 24.0));
            }
            if e.fill {
                o.set_rgb(c"fill", e.rgb);
            }
            if e.hatch {
                o.set_num(c"hatchAngle", -e.angle);
                o.set_num(c"hatchSpacing", e.spacing * self.job.scale);
            }
        }
        Some((o, self.job))
    }

    fn path(&mut self, e: Item) {
        let edges = e.len() - i32::from(!e.closed);
        let curved = (0..edges).any(|i| e.at(i).bulge.abs() > 1e-9);
        if !curved {
            let kind = if !e.closed && e.len() == 2 {
                c"line"
            } else {
                c"polyline"
            };
            let Some((mut o, job)) = self.make_shape(e, kind, e.len()) else {
                return;
            };
            let mut pts = o.field(c"pts");
            for q in e.vertices {
                pts.push_point(job.plan_pos(q.pos));
            }
            if e.closed {
                o.set_flag(c"closed", true);
            }
            return;
        }
        let mut i = 0;
        while i < edges && !self.job.failed {
            let a = self.job.plan_pos(e.at(i).pos);
            let b = self.job.plan_pos(e.at(i + 1).pos);
            if dist(a, b) < 1e-05 {
                i += 1;
                continue;
            }
            let t = e.at(i).bulge;
            let arc = t.abs() > 1e-9;
            let kind = if arc { c"arc" } else { c"line" };
            let Some((mut o, job)) = self.make_shape(e, kind, if arc { 3 } else { 2 }) else {
                return;
            };
            let mut pts = o.field(c"pts");
            pts.push_point(a);
            if arc {
                let mid = add(mul(add(a, b), 0.5), mul(perp(sub(b, a)), t * 0.5));
                if mid.x.abs() > 10000000.0 || mid.y.abs() > 10000000.0 {
                    job.failed = true;
                }
                pts.push_point(mid);
            }
            pts.push_point(b);
            i += 1;
        }
    }

    fn item(&mut self, e: Item) {
        if e.kind == IMPORT_PATH && !e.ellipse {
            self.path(e);
            return;
        }
        let scale = self.job.scale;
        if e.kind == IMPORT_LABEL {
            let Some((mut o, job)) = self.make_shape(e, c"text", 0) else {
                return;
            };
            o.set_pt(c"at", job.plan_pos(e.anchor));
            o.set_str(c"text", e.label());
            o.set_num(c"size", e.height * scale);
            o.set_num(c"angle", -e.angle);
            let align = match e.align {
                1 => c"center",
                2 => c"right",
                _ => c"left",
            };
            o.set_text(c"align", align);
        } else if e.kind == IMPORT_ARC && e.sweep < 2.0 * PI - 1e-09 {
            let Some((mut o, job)) = self.make_shape(e, c"arc", 3) else {
                return;
            };
            let mut pts = o.field(c"pts");
            for k in 0..3 {
                let turn = e.angle + e.sweep * k as f64 * 0.5;
                let p = add(e.anchor, rotate(v(e.radius, 0.0), turn));
                pts.push_point(job.plan_pos(p));
            }
        } else {
            let kind = if e.ellipse {
                c"ellipse"
            } else if e.kind == IMPORT_POINT {
                c"point"
            } else {
                c"circle"
            };
            let Some((mut o, job)) = self.make_shape(e, kind, 1) else {
                return;
            };
            o.field(c"pts").push_point(job.plan_pos(e.anchor));
            if e.ellipse {
                o.set_num(c"rx", e.radius * scale);
                o.set_num(c"ry", e.height * scale);
                o.set_num(c"rot", -e.angle);
            } else if e.kind != IMPORT_POINT {
                o.set_num(c"r", e.radius * scale);
            }
        }
    }
}

/// Layer assignments other than the default CAD layer.
fn filtered_map(data: PlanRef, options: PlanRef) -> Doc {
    let map = options.field(c"layerMap");
    let mut filtered = Doc::new(OBJECT);
    if !map.is_null() {
        let mut out = filtered.edit();
        for layer in data.field(c"layers").children() {
            let name = layer.text(c"name");
            let key = map.text(name);
            if !key.is_empty() && key != c"cad-import" {
                out.set_text(name, key);
            }
        }
    }
    filtered
}

/// The drawing's file name without a DXF or DWG extension.
fn drawing_title(name: &CStr) -> CString {
    let bytes = name.to_bytes();
    let mut title = &bytes[..bytes.len().min(1023)];
    if let Some(dot) = title.iter().rposition(|&b| b == b'.') {
        let ext = &title[dot..];
        if ext.eq_ignore_ascii_case(b".dxf") || ext.eq_ignore_ascii_case(b".dwg") {
            title = &title[..dot];
        }
    }
    CString::new(title).unwrap_or_default()
}

/* Stage drawings, annotations and site geometry together. A failed conversion
or empty layer selection cannot leave half a drawing in the plan. */

/// # Safety
/// The open plan must be live, and nothing else may edit it, the drawing or
/// the options during the call.
unsafe fn apply_drawing(src: Source, name: &CStr, options: PlanRef, interactive: bool) -> bool {
    let levels = get(plan(), cptr(c"levels"));
    let level = options.text(c"levelId");
    let mut target = if level.is_empty() {
        floor_data()
    } else {
        find_id(levels, cptr(level))
    };
    if target.is_null() {
        return false;
    }
    let mut job = Drawing::new(src, options);
    let placement = options.text(c"placement");
    if placement == c"beside" {
        let b = drawing_bounds(plan(), id(target));
        job.at = if b.valid {
            v((b.hi.x + 120.5).floor(), (b.lo.y + 0.5).floor())
        } else {
            v(0.0, 0.0)
        };
    } else if placement == c"origin" {
        job.at = v(0.0, 0.0);
    }
    if !job.ext.valid || job.at.x.abs() > 10000000000.0 || job.at.y.abs() > 10000000000.0 {
        job.failed = true;
    }
    let mut survey = job.terrain_data();
    let mut placed: *mut Json = null_mut();
    let mut imported = false;
    if job.count != 0 && !job.failed {
        if options.text(c"mode") == c"editable" {
            let mut staged = Doc::new(OBJECT);
            let mut edit = Editable {
                job: &mut job,
                staged: staged.edit(),
                level: PlanRef::from_raw(target).text(c"id"),
                objects: 0,
                vertices: 0,
            };
            let mut i = 0;
            while i < src.len() && !edit.job.failed {
                if edit.job.uses[i] == STORE {
                    edit.item(src.item(i));
                }
                i += 1;
            }
            let objects = edit.objects;
            if !job.failed && objects != 0 {
                let mut plan_out = Out::from_raw(plan());
                let mut staged_out = staged.edit();
                move_items(&mut plan_out, &mut staged_out, c"cadShapes");
                move_items(&mut plan_out, &mut staged_out, c"annotations");
                imported = true;
            }
        } else {
            let mut serial = Doc::new(OBJECT);
            assign_entity_id(serial.edit().as_mut_ptr(), cptr(c"cadData"));
            let data = job.pack_drawing(Some(serial.view().text(c"id")), Some(name));
            core::mem::drop(serial);
            if let Some(mut data) = data {
                let mut map = filtered_map(data.view(), options);
                placed = place_import(
                    plan(),
                    data.edit().as_mut_ptr(),
                    id(target),
                    job.at,
                    map.edit().as_mut_ptr(),
                );
                if !placed.is_null() {
                    Out::from_raw(placed).set_text(c"name", &drawing_title(name));
                    imported = true;
                }
            }
        }
        if !imported {
            job.failed = true;
        }
    }
    if !job.failed && survey.view().count() != 0 {
        apply_survey(&mut survey);
        if !imported {
            target = site_floor(plan());
        }
        imported = true;
    }
    if interactive && imported {
        let mut i = 0;
        while i < count(levels) {
            if at(levels, i) == target && i != app.level {
                change_floor(i);
            }
            i += 1;
        }
        set_tool(SELECT_TOOL);
        select_one(placed);
    }
    imported
}

/// # Safety
/// `path` must be a terminated wide path, and the open plan must be live.
#[no_mangle]
pub unsafe extern "C" fn import_dxf(path: *mut u16) -> bool {
    let file = read_dxf(path);
    let Some(src) = Source::from_raw(file) else {
        return false;
    };
    let mut options = Doc::new(OBJECT);
    let mut o = options.edit();
    o.set_text(c"mode", c"editable");
    if src.file.units == 0 {
        o.set_text(c"units", c"in");
    }
    let ok = apply_drawing(src, c"Drawing", options.view(), false);
    free_dxf(file);
    ok
}

/* Import dialog */

#[repr(C)]
#[derive(Copy, Clone)]
struct ImportOptions {
    pub file: *mut DxfFile,
    pub draft: *mut Json,
    pub layers: *mut Json,
}

unsafe extern "C" fn choose_layers(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let s = &*(ctx as *const ImportOptions);
    let changes = PlanRef::from_raw(changes);
    let editable = changes.text(c"mode") == c"editable";
    let layers = changes.flag(c"_layers");
    enable_inspector_field(h, cptr(c"join"), !editable);
    if layers {
        edit_import_layers(h, s.layers, null_mut(), s.draft, CAD_MAP_NEW);
    }
}

#[derive(Clone, Copy)]
struct DxfView {
    center: V,
    origin: V,
    zoom: f64,
}

fn preview_pos(view: DxfView, p: V) -> tagPOINT {
    let q = mul(sub(p, view.center), view.zoom);
    tagPOINT {
        x: (view.origin.x + q.x).round() as i32,
        y: (view.origin.y - q.y).round() as i32,
    }
}

/// Screen points for an item, stopping once a path reaches `budget` points.
fn preview_points(view: DxfView, e: Item, budget: i32) -> Vec<tagPOINT> {
    let mut pts = Vec::new();
    if e.kind == IMPORT_PATH {
        let mut i = 0;
        while i < e.len() && (pts.len() as i32) < budget {
            let (a, b) = (e.at(i), e.at(i + 1));
            pts.push(preview_pos(view, a.pos));
            let arc = if i + 1 < e.len() || e.closed {
                bulge_arc(a.pos, b.pos, a.bulge)
            } else {
                None
            };
            if let Some((center, radius, start, span)) = arc {
                let segments = arc_steps(span);
                for k in 1..segments {
                    let turn = start + span * k as f64 / segments as f64;
                    pts.push(preview_pos(view, add(center, rotate(v(radius, 0.0), turn))));
                }
            }
            i += 1;
        }
        if e.closed && pts.len() > 1 && (pts.len() as i32) < budget {
            pts.push(pts[0]);
        }
    } else {
        let sweep = if e.kind == IMPORT_ARC {
            e.sweep
        } else {
            2.0 * PI
        };
        for i in 0..=64 {
            let angle = e.angle + sweep * i as f64 / 64.0;
            pts.push(preview_pos(
                view,
                add(e.anchor, rotate(v(e.radius, 0.0), angle)),
            ));
        }
    }
    pts
}

/// Convert 0xRRGGBB to a GDI COLORREF.
fn gdi_color(c: u32) -> u32 {
    ((c >> 16) & 0xff) | (((c >> 8) & 0xff) << 8) | ((c & 0xff) << 16)
}

/// # Safety
/// `dc` must be a live device context.
unsafe fn preview_shape(dc: *mut c_void, view: DxfView, e: Item, budget: &mut i32) {
    let ink = gdi_color(cad_paper_color(e.rgb, e.fill, false));
    SetDCPenColor(dc, ink);
    SetDCBrushColor(dc, ink);
    if e.kind == IMPORT_POINT || e.kind == IMPORT_LABEL {
        let anchor = preview_pos(view, e.anchor);
        MoveToEx(dc, anchor.x - 2, anchor.y, null_mut());
        LineTo(dc, anchor.x + 3, anchor.y);
        if e.kind == IMPORT_POINT {
            MoveToEx(dc, anchor.x, anchor.y - 2, null_mut());
            LineTo(dc, anchor.x, anchor.y + 3);
        }
        *budget -= 2;
        return;
    }
    let mut pts = preview_points(view, e, *budget);
    let n = pts.len() as i32;
    if n >= 3 && e.fill {
        Polygon(dc, pts.as_mut_ptr(), n);
    } else if n >= 2 {
        Polyline(dc, pts.as_mut_ptr(), n);
    }
    *budget -= n;
}

/// The status line under the preview.
fn preview_caption(
    width: &[u8],
    height: &[u8],
    objects: i32,
    converted: i32,
    tip: &CStr,
) -> CString {
    let mut label = Vec::with_capacity(128);
    label.extend_from_slice(width);
    label.extend_from_slice(b" x ");
    label.extend_from_slice(height);
    label.extend_from_slice(
        format!("\n{objects} CAD objects, {converted} for terrain\n").as_bytes(),
    );
    label.extend_from_slice(tip.to_bytes());
    limited_text(label, 511)
}

unsafe extern "C" fn dxf_preview(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let s = &*(ctx as *const ImportOptions);
    let Some(src) = Source::from_raw(s.file) else {
        return;
    };
    let draft = PlanRef::from_raw(draft);
    let job = Drawing::new(src, draft);
    let mut tm = tagTEXTMETRICW::default();
    GetTextMetricsW(dc, &mut tm);
    FillRect(dc, &mut r, GetSysColorBrush(5));
    let mut status = r;
    r.bottom -= 3 * (tm.tmHeight + 2) + 4;
    status.top = r.bottom;
    let size = sub(job.ext.hi, job.ext.lo);
    let mut budget = 60000;
    let mut converted = 0;
    let mut z = false;
    if job.ext.valid && r.bottom - r.top > 28 && r.right - r.left > 28 {
        let zoom = (((r.right - r.left - 22) as f64) / size.x.max(0.001))
            .min(((r.bottom - r.top - 22) as f64) / size.y.max(0.001));
        let view = DxfView {
            center: mul(add(job.ext.hi, job.ext.lo), 0.5),
            origin: v(
                ((r.left + r.right) as f64) * 0.5,
                ((r.top + r.bottom) as f64) * 0.5,
            ),
            zoom,
        };
        let saved = SaveDC(dc);
        SelectObject(dc, GetStockObject(19));
        SelectObject(dc, GetStockObject(18));
        for (e, &use_) in src.items().zip(&job.uses) {
            if use_ == SKIP {
                continue;
            }
            if use_ == ELEVATION || use_ == PERIMETER {
                converted += 1;
                if use_ == ELEVATION {
                    z = z || e.z != 0.0 || e.vertices.iter().any(|q| q.z != 0.0);
                }
            }
            if budget > 0 {
                preview_shape(dc, view, e, &mut budget);
            }
        }
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
    let mut width = [0u8; 64];
    let mut height = [0u8; 64];
    plan_length(width.as_mut_ptr().cast(), size.x * job.scale, plan());
    plan_length(height.as_mut_ptr().cast(), size.y * job.scale, plan());
    let mut tip = c"";
    if !job.ext.valid {
        tip = c"No objects selected";
    } else if draft.text(c"placement") == c"keep"
        && job.origin.x.abs().max(job.origin.y.abs()) > 60000.0
    {
        tip = c"Far from plan origin";
    } else if converted != 0
        && !z
        && draft
            .field(c"convert")
            .children()
            .any(|c| c.as_text() == c"elevation")
    {
        tip = c"All elevations are zero";
    }
    if tip.is_empty() && budget <= 0 {
        tip = c"Preview simplified";
    }
    let label = preview_caption(
        buffer_text(&width),
        buffer_text(&height),
        job.count,
        converted,
        tip,
    );
    let mut caption = [0u16; 512];
    wide(caption.as_mut_ptr(), caption.len() as i32, cptr(&label));
    SetTextColor(dc, GetSysColor(8));
    SetBkMode(dc, 1);
    DrawTextW(
        dc,
        caption.as_mut_ptr(),
        -1,
        &mut status,
        (1 | 2048 | 32768) as u32,
    );
}

/// Initial import options. Fills `layers` with copies of the used layers.
///
/// # Safety
/// The open plan must be null or live.
unsafe fn drawing_defaults(src: Source, mut layers: Out) -> Doc {
    let mut options = Doc::new(OBJECT);
    let mut o = options.edit();
    o.set_text(c"units", unit_of(dxf_guess(src.raw())).1);
    o.set_str(c"levelId", raw_text(level_id()));
    o.set_text(c"mode", c"group");
    let beside = drawing_bounds(plan(), level_id()).valid;
    o.set_text(c"placement", if beside { c"beside" } else { c"origin" });
    o.set_flag(c"points", false);
    o.set_flag(c"text", true);
    o.set_flag(c"fills", true);
    o.set_flag(c"join", true);
    let mut hidden = o.array(c"hidden");
    for i in 0..src.layers.count() {
        let l = src.layer(i);
        if l.num(c"count") == 0.0 {
            continue;
        }
        if let Some(copy) = src.copy_layer(i) {
            layers.push(copy);
        }
        if !l.option(c"on", true) || l.flag(c"frozen") {
            hidden.push_text(l.text(c"name"));
        }
    }
    if hidden.len() == layers.len() {
        o.unset(c"hidden");
    }
    options
}

/// The "Contents" line of the import dialog.
fn contents_summary(file: &DxfFile, layers: i32) -> CString {
    let version: Vec<u8> = file.version.iter().map(|&c| c as u8).collect();
    let version = buffer_text(&version);
    let mut text = if version.is_empty() {
        b"DXF".to_vec()
    } else {
        version.to_vec()
    };
    let rest = format!(
        ", {} objects on {} layers, {} skipped",
        file.count, layers, file.skipped
    );
    text.extend_from_slice(rest.as_bytes());
    limited_text(text, 255)
}

/// Unit choices, marking the unit the file declares or the importer guesses.
///
/// # Safety
/// `file` must be a drawing from the DXF reader.
unsafe fn unit_choices(file: *mut DxfFile) -> CString {
    const NAMES: [&str; 6] = [
        "Inches",
        "Feet",
        "Millimeters",
        "Centimeters",
        "Meters",
        "Yards",
    ];
    let guess = dxf_guess(file);
    let table: *mut DxfUnit = (&raw mut dxf_units).cast();
    let mut text = Vec::with_capacity(128);
    for (i, unit_name) in NAMES.iter().enumerate() {
        let entry = table.wrapping_add(i);
        let unit = *entry;
        if i != 0 {
            text.push(b'|');
        }
        text.extend_from_slice(raw_text(unit.id).unwrap_or(c"").to_bytes());
        text.push(b'=');
        text.extend_from_slice(unit_name.as_bytes());
        if entry == guess {
            let note: &[u8] = if (*file).units == unit.code {
                b" (file units)"
            } else {
                b" (estimated)"
            };
            text.extend_from_slice(note);
        }
    }
    limited_text(text, 319)
}

/// Offset of the file name within a terminated wide path.
///
/// # Safety
/// `path` must be a terminated wide string.
unsafe fn file_name_start(path: *const u16) -> usize {
    let mut len = 0;
    while *path.add(len) != 0 {
        len += 1;
    }
    let units = core::slice::from_raw_parts(path, len);
    units
        .iter()
        .rposition(|&c| c == 92 || c == 47)
        .map_or(0, |i| i + 1)
}

/// # Safety
/// `path` must be a terminated wide path and `exe` null or one. The open plan
/// and main window must be live.
#[no_mangle]
pub unsafe extern "C" fn import_drawing(path: *mut u16, exe: *mut u16) -> i32 {
    let mut cursor: *mut c_void = SetCursor(LoadCursorW(null_mut(), 32514usize as *mut u16));
    let file: *mut DxfFile = if !exe.is_null() {
        read_dwg(exe, path)
    } else {
        read_dxf(path)
    };
    SetCursor(cursor);
    let Some(src) = Source::from_raw(file) else {
        return -1;
    };
    let part = path.add(file_name_start(path));
    let mut name = [0u8; 1024];
    if WideCharToMultiByte(
        65001,
        0,
        part,
        -1,
        name.as_mut_ptr().cast(),
        name.len() as i32,
        null_mut(),
        null_mut(),
    ) == 0
    {
        name[..8].copy_from_slice(b"Drawing\0");
    }
    let mut layers = Doc::new(ARRAY);
    let options = drawing_defaults(src, layers.edit());
    let summary = contents_summary(src.file, layers.view().count());
    let unit_labels = unit_choices(file);
    let name_ptr: *mut i8 = name.as_mut_ptr().cast();
    let mut f: [Setting; 13] = [
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"_file"),
            label: wide_ptr!("Source file"),
            type_: READ_FIELD,
            options: name_ptr,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"_contents"),
            label: wide_ptr!("Contents"),
            type_: READ_FIELD,
            options: cptr(&summary),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"units"),
            label: wide_ptr!("Drawing units"),
            type_: CHOICE,
            options: cptr(&unit_labels),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"levelId"),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            items: get(plan(), cptr(c"levels")),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"placement"),
            label: wide_ptr!("Placement"),
            type_: CHOICE,
            options: cptr(
                c"beside=Beside existing plan|origin=Top left at plan origin|keep=Keep source coordinates",
            ),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"mode"),
            label: wide_ptr!("Import as"),
            type_: CHOICE,
            options: cptr(c"group=One movable drawing|editable=Editable CAD objects"),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: cptr(c"_layers"),
            label: wide_ptr!("Layers and terrain"),
            type_: ACTION_FIELD,
            options: cptr(c"Layer Mapping..."),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"text"),
            label: wide_ptr!("Text and labels"),
            type_: CHECK_BOX,
            initial: 1.0,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"fills"),
            label: wide_ptr!("Fills and hatches"),
            type_: CHECK_BOX,
            initial: 1.0,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"points"),
            label: wide_ptr!("Points"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"join"),
            label: wide_ptr!("Join lines in grouped drawing"),
            type_: CHECK_BOX,
            initial: 1.0,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"_terrain"),
            label: wide_ptr!("Terrain"),
            type_: READ_FIELD,
            options: cptr(c"Mapped survey data goes to the first floor."),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Objects"),
            path: cptr(c"_limit"),
            label: wide_ptr!("Editable objects"),
            type_: READ_FIELD,
            options: cptr(c"Up to 10,000 objects and 100,000 vertices."),
            ..Default::default()
        },
    ];
    let mut info = ImportOptions {
        file,
        draft: options.as_ptr(),
        layers: layers.as_ptr(),
    };
    let mut ui = Inspector {
        title: wide_ptr!("Import Drawing"),
        target: options.as_ptr(),
        fields: f.as_mut_ptr(),
        count: f.len() as i32,
        owner: app.main,
        ..Default::default()
    };
    ui.on_edit = Some(choose_layers);
    ui.context = (&raw mut info).cast();
    ui.diagram = Some(dxf_preview);
    let mut result = 0;
    if inspect_settings(&mut ui) {
        cursor = SetCursor(LoadCursorW(null_mut(), 32514usize as *mut u16));
        let title = CStr::from_bytes_until_nul(&name).unwrap_or(c"Drawing");
        let options_view = PlanRef::from_raw(options.as_ptr());
        result = if apply_drawing(src, title, options_view, true) {
            1
        } else {
            -2
        };
        SetCursor(cursor);
    }
    core::mem::drop(options);
    core::mem::drop(layers);
    free_dxf(file);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoded drawing that frees itself.
    struct File(*mut DxfFile);

    impl File {
        fn parse(text: &str) -> Self {
            let mut bytes = text.as_bytes().to_vec();
            // SAFETY: the reader copies the bytes before decoding them.
            let file = unsafe { parse_dxf(bytes.as_mut_ptr().cast(), bytes.len()) };
            assert!(!file.is_null(), "drawing should decode");
            Self(file)
        }

        fn source(&self) -> Source<'_> {
            // SAFETY: the reader's file stays live and unchanged until drop.
            unsafe { Source::from_raw(self.0) }.unwrap()
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            // SAFETY: this test owns the file.
            unsafe { free_dxf(self.0) }
        }
    }

    fn tree(text: &str) -> Doc {
        let mut bytes = text.as_bytes().to_vec();
        let len = bytes.len();
        bytes.push(0);
        // SAFETY: parse reads `len` bytes and returns a new tree or null.
        unsafe { Doc::from_raw(crate::parse(bytes.as_mut_ptr().cast(), len)) }.expect("valid JSON")
    }

    fn points(view: PlanRef) -> Vec<(f64, f64)> {
        view.children()
            .map(|p| (p.num(c"x"), p.num(c"y")))
            .collect()
    }

    fn piece(pool: &mut Vec<V>, pts: &[V], index: i32) -> Piece {
        let k = pool.len();
        pool.extend_from_slice(pts);
        Piece::new(None, k..pool.len(), index)
    }

    fn runs(pieces: &mut [Piece], pool: &[V], tolerance: f64) -> Vec<(Vec<(f64, f64)>, bool)> {
        let mut out = Vec::new();
        join_pieces(pieces, pool, tolerance, |shape, pts, closed| {
            assert!(shape.is_none());
            out.push((pts.iter().map(|p| (p.x, p.y)).collect(), closed));
        });
        out
    }

    const ORDERED: &str = "0\nSECTION\n2\nENTITIES\n\
        0\nLINE\n8\nPipe\n62\n1\n10\n0\n20\n0\n11\n5\n21\n0\n\
        0\nLINE\n8\nFence\n62\n3\n10\n0\n20\n5\n11\n5\n21\n5\n\
        0\nLINE\n8\nPipe\n62\n1\n10\n5\n20\n0\n11\n9\n21\n0\n\
        0\nLINE\n8\nFence\n62\n3\n10\n9\n20\n5\n11\n5\n21\n5\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn joins_a_loop_of_reversed_runs() {
        let mut pool = Vec::new();
        let mut pieces = vec![
            piece(&mut pool, &[v(0.0, 0.0), v(5.0, 0.0)], 0),
            piece(&mut pool, &[v(5.0, 5.0), v(5.0, 0.0)], 1),
            piece(&mut pool, &[v(5.0, 5.0), v(0.0, 5.0)], 2),
            piece(&mut pool, &[v(0.0, 0.0), v(0.0, 5.1)], 3),
        ];
        let result = runs(&mut pieces, &pool, 0.5);
        assert_eq!(result.len(), 1);
        let (pts, closed) = &result[0];
        assert!(closed);
        // The joining endpoint comes from the run already being extended.
        assert_eq!(pts, &[(0.0, 0.0), (0.0, 5.0), (5.0, 5.0), (5.0, 0.0)]);
    }

    #[test]
    fn keeps_separate_runs_and_ignores_snapping_without_tolerance() {
        let mut pool = Vec::new();
        let mut pieces = vec![
            piece(&mut pool, &[v(0.0, 0.0), v(1.0, 0.0)], 0),
            piece(&mut pool, &[v(1.0, 0.0), v(2.0, 0.0), v(3.0, 0.0)], 1),
            piece(&mut pool, &[v(10.0, 0.0), v(11.0, 0.0)], 2),
        ];
        let result = runs(&mut pieces, &pool, 0.5);
        assert_eq!(result.len(), 2);
        assert_eq!(
            result[0].0,
            [(3.0, 0.0), (2.0, 0.0), (1.0, 0.0), (0.0, 0.0)]
        );
        assert!(!result[0].1);
        assert_eq!(result[1].0, [(11.0, 0.0), (10.0, 0.0)]);
        let mut empty: Vec<Piece> = Vec::new();
        assert!(runs(&mut empty, &[], 0.5).is_empty());
    }

    #[test]
    fn sorts_are_total_for_invalid_coordinates() {
        let nan = f64::NAN;
        assert_eq!(order(1.0, 2.0), Ordering::Less);
        assert_eq!(order(2.0, 2.0), Ordering::Equal);
        assert_eq!(order(nan, 2.0), Ordering::Greater);
        assert_eq!(order(nan, nan), Ordering::Equal);
        let mut pool = Vec::new();
        let mut pieces = vec![
            piece(&mut pool, &[v(nan, 0.0), v(1.0, 0.0)], 0),
            piece(&mut pool, &[v(1.0, 0.0), v(nan, 1.0)], 1),
        ];
        let result = runs(&mut pieces, &pool, 0.5);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].0.len(), 3);
        let a = DxfVertex {
            pos: v(1.0, 2.0),
            z: nan,
            bulge: 0.0,
        };
        assert!(same_station(&a, &a));
        assert_eq!(station_order(&a, &a), Ordering::Equal);
    }

    #[test]
    fn outline_prefers_closed_then_larger() {
        let mut best = Outline::default();
        let square = [v(0.0, 0.0), v(4.0, 0.0), v(4.0, 4.0), v(0.0, 4.0)];
        best.offer(&square[..2], true);
        assert!(best.vertices.is_empty());
        best.offer(&square, false);
        assert!(!best.closed && (best.score - 12.0).abs() < 1e-12);
        best.offer(&[v(0.0, 0.0), v(2.0, 0.0), v(2.0, 2.0)], true);
        assert!(best.closed && best.vertices.len() == 3);
        best.offer(&square, false);
        assert_eq!(best.vertices.len(), 3);
        best.offer(&square, true);
        assert!(best.closed && (best.score - 16.0).abs() < 1e-12);
        best.offer(&[v(0.0, 0.0), v(0.5, 0.0), v(0.5, 0.5)], true);
        assert_eq!(best.vertices.len(), 4);
    }

    #[test]
    fn titles_drop_cad_extensions() {
        assert_eq!(drawing_title(c"site.DXF").as_bytes(), b"site");
        assert_eq!(drawing_title(c"a.b.dwg").as_bytes(), b"a.b");
        assert_eq!(drawing_title(c"plan.pdf").as_bytes(), b"plan.pdf");
        assert_eq!(drawing_title(c".dxf").as_bytes(), b"");
        let long = CString::new(vec![b'x'; 1100]).unwrap();
        assert_eq!(drawing_title(&long).as_bytes().len(), 1023);
    }

    #[test]
    fn captions_and_colors_match_native_formatting() {
        assert_eq!(gdi_color(0x123456), 0x563412);
        let label = preview_caption(b"10'", b"5'", 3, 1, c"Preview simplified");
        assert_eq!(
            label.as_bytes(),
            b"10' x 5'\n3 CAD objects, 1 for terrain\nPreview simplified"
        );
        let long = vec![b'w'; 600];
        assert_eq!(preview_caption(&long, b"", 0, 0, c"").as_bytes().len(), 511);
        assert_eq!(buffer_text(b"ab\0cd"), b"ab");
        assert_eq!(buffer_text(b"abc"), b"abc");
        let view = DxfView {
            center: v(10.0, 10.0),
            origin: v(100.0, 50.0),
            zoom: 2.0,
        };
        let p = preview_pos(view, v(12.25, 9.0));
        assert_eq!((p.x, p.y), (105, 52));
        let mut o = Doc::new(OBJECT);
        o.edit().set_rgb(c"c", 0xFF0A0B0C);
        assert_eq!(o.view().text(c"c"), c"#0a0b0c");
    }

    #[test]
    fn grouped_drawing_joins_lines_by_style() {
        let file = File::parse(ORDERED);
        let options = tree(r#"{"units":"in","join":true}"#);
        let mut origin = V::default();
        // SAFETY: every argument is live for the call.
        let data = unsafe {
            dxf_data(
                file.0,
                cptr(c"key"),
                cptr(c"Ordered"),
                options.as_ptr(),
                &mut origin,
            )
        };
        let data = unsafe { Doc::from_raw(data) }.expect("drawing data");
        let view = data.view();
        assert_eq!(view.text(c"id"), c"key");
        assert_eq!(view.text(c"units"), c"in");
        let shapes = view.field(c"shapes");
        assert_eq!(shapes.count(), 2);
        assert_eq!(shapes.at(0).field(c"p").count(), 6);
        assert_eq!(shapes.at(1).field(c"p").count(), 6);
        assert_ne!(shapes.at(0).num(c"l"), shapes.at(1).num(c"l"));
        assert_eq!(view.num(c"count"), 4.0);
        assert_eq!((view.num(c"w"), view.num(c"h")), (9.0, 5.0));
        assert_eq!((origin.x, origin.y), (0.0, -5.0));

        let separate = tree(r#"{"units":"in","join":false}"#);
        let data = unsafe {
            dxf_data(
                file.0,
                null_mut(),
                null_mut(),
                separate.as_ptr(),
                null_mut(),
            )
        };
        let data = unsafe { Doc::from_raw(data) }.expect("drawing data");
        assert_eq!(data.view().field(c"shapes").count(), 4);
        assert!(
            unsafe { dxf_data(null_mut(), null_mut(), null_mut(), null_mut(), null_mut()) }
                .is_null()
        );
    }

    #[test]
    fn grouped_drawing_packs_arcs_and_respects_filters() {
        let file = File::parse(
            "0\nSECTION\n2\nENTITIES\n\
             0\nLWPOLYLINE\n90\n3\n10\n0\n20\n0\n10\n100\n20\n0\n42\n1\n10\n100\n20\n50\n\
             0\nTEXT\n1\nNote\n10\n5\n20\n10\n\
             0\nHATCH\n2\nSOLID\n91\n1\n92\n2\n72\n0\n73\n1\n93\n4\n\
             10\n0\n20\n0\n10\n50\n20\n0\n10\n50\n20\n50\n10\n0\n20\n50\n97\n0\n\
             0\nENDSEC\n0\nEOF\n",
        );
        let options = tree(r#"{"units":"in","fills":false,"text":false}"#);
        let mut origin = V::default();
        let data = unsafe {
            dxf_data(
                file.0,
                cptr(c"key"),
                cptr(c"Curves"),
                options.as_ptr(),
                &mut origin,
            )
        };
        let data = unsafe { Doc::from_raw(data) }.expect("drawing data");
        let view = data.view();
        let shapes = view.field(c"shapes");
        assert_eq!(view.num(c"count"), 1.0);
        // One arc and one straight run remain after filtering.
        assert_eq!(shapes.count(), 2);
        assert_eq!(shapes.at(0).text(c"t"), c"ar");
        assert!((shapes.at(0).num(c"r") - 25.0).abs() < 1e-9);
        assert_eq!(shapes.at(1).text(c"t"), c"pl");
        assert!((view.num(c"w") - 125.0).abs() < 1e-9);
        assert!((view.num(c"h") - 50.0).abs() < 1e-9);
        assert!(dist(origin, v(0.0, -50.0)) < 1e-6);
    }

    #[test]
    fn grouped_drawing_fails_over_budget() {
        let file = File::parse(ORDERED);
        let options = tree(r#"{"units":"in"}"#);
        let mut job = Drawing::new(file.source(), options.view());
        job.budget = 3;
        assert!(job.pack_drawing(None, None).is_none());
        assert!(job.failed);
    }

    #[test]
    fn survey_layers_become_site_perimeter_and_points() {
        let file = File::parse(
            "0\nSECTION\n2\nENTITIES\n\
             0\nLINE\n8\nParcel\n10\n0\n20\n0\n11\n120\n21\n0\n\
             0\nLINE\n8\nParcel\n10\n120\n20\n80\n11\n120\n21\n0\n\
             0\nLINE\n8\nParcel\n10\n120\n20\n80\n11\n0\n21\n80\n\
             0\nLINE\n8\nParcel\n10\n0\n20\n80\n11\n0\n21\n0\n\
             0\nPOINT\n8\nGround\n10\n60\n20\n40\n30\n7\n\
             0\nENDSEC\n0\nEOF\n",
        );
        let options =
            tree(r#"{"units":"in","convert":{"Parcel":"perimeter","Ground":"elevation"}}"#);
        let mut job = Drawing::new(file.source(), options.view());
        assert_eq!(job.count, 0);
        assert_eq!(
            job.uses,
            [PERIMETER, PERIMETER, PERIMETER, PERIMETER, ELEVATION]
        );
        job.at = v(0.0, 0.0);
        let t = job.terrain_data();
        assert!(!job.failed);
        let mut ring = points(t.view().field(c"perimeter"));
        assert_eq!(ring.len(), 4);
        ring.sort_by(|a, b| order(a.0, b.0).then(order(a.1, b.1)));
        assert_eq!(ring, [(0.0, 0.0), (0.0, 80.0), (120.0, 0.0), (120.0, 80.0)]);
        let stations = t.view().field(c"points");
        assert_eq!(stations.count(), 1);
        let p = stations.at(0).field(c"p");
        assert_eq!((p.num(c"x"), p.num(c"y")), (60.0, 40.0));

        let hidden = tree(r#"{"units":"in","hidden":["Parcel"],"convert":{"Parcel":"perimeter"}}"#);
        let job = Drawing::new(file.source(), hidden.view());
        assert_eq!(job.uses[..4], [SKIP; 4]);
        assert_eq!(job.uses[4], STORE);
    }

    #[test]
    fn moving_items_transfers_ownership() {
        let mut src = tree(r#"{"points":[{"z":1},{"z":2}],"lines":[]}"#);
        let mut dst = tree(r#"{"points":[{"z":0}]}"#);
        move_items(&mut dst.edit(), &mut src.edit(), c"points");
        move_items(&mut dst.edit(), &mut src.edit(), c"lines");
        assert_eq!(src.view().field(c"points").count(), 0);
        let moved = dst.view().field(c"points");
        let z: Vec<f64> = moved.children().map(|p| p.num(c"z")).collect();
        assert_eq!(z, [0.0, 1.0, 2.0]);
        assert!(dst.view().field(c"lines").is_null());
    }

    #[test]
    fn filtered_map_skips_default_layers() {
        let data = tree(r#"{"layers":[{"name":"A"},{"name":"B"},{"name":"C"}]}"#);
        let options = tree(r#"{"layerMap":{"A":"walls","B":"cad-import"}}"#);
        let map = filtered_map(data.view(), options.view());
        assert_eq!(map.view().count(), 1);
        assert_eq!(map.view().text(c"A"), c"walls");
        let none = filtered_map(data.view(), data.view());
        assert_eq!(none.view().count(), 0);
    }

    #[test]
    fn contents_line_uses_version_or_default() {
        let file = File::parse(ORDERED);
        let summary = contents_summary(file.source().file, 2);
        assert_eq!(summary.as_bytes(), b"DXF, 4 objects on 2 layers, 0 skipped");
    }
}
