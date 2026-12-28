//! Convert a decoded CAD drawing into a grouped drawing, editable CAD objects
//! or survey data. The reader's file and the option trees are borrowed through
//! checked views, every working buffer is an owned vector, and output trees are
//! only edited through `Out`, which ties each edit to an exclusive borrow.
use crate::dxf::{bulge_arc, DecodedDxf, DxfHeader, DxfShape};
use crate::*;
use core::cmp::Ordering;
use core::ffi::CStr;
use core::ops::{Deref, Range};
use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::rc::Rc;

const PI: f64 = 3.141592653589793;
const SKIP: i32 = 0;
const STORE: i32 = 1;
const PERIMETER: i32 = 2;
const ELEVATION: i32 = 3;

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
    dash: &'a CStr,
    label: Option<&'a CStr>,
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
        self.dash
    }
    fn label(self) -> Option<&'a CStr> {
        self.label
    }
}

#[derive(Clone, Copy)]
enum DxfItems<'a> {
    Decoded(&'a [DxfShape]),
    Native(&'a [Item<'a>]),
}

/// A decoded drawing borrowed for one conversion.
#[derive(Clone, Copy)]
struct Source<'a> {
    file: &'a DxfHeader,
    items: DxfItems<'a>,
    layers: PlanRef<'a>,
}

impl<'a> Source<'a> {
    fn decoded(file: &'a DecodedDxf) -> Self {
        Self {
            file: &file.header,
            items: DxfItems::Decoded(&file.shapes),
            layers: file.layers.view(),
        }
    }

    fn len(self) -> usize {
        match self.items {
            DxfItems::Decoded(items) => items.len(),
            DxfItems::Native(items) => items.len(),
        }
    }

    fn item(self, i: usize) -> Item<'a> {
        match self.items {
            DxfItems::Decoded(items) => {
                let shape = &items[i];
                Item {
                    e: &shape.item,
                    vertices: &shape.path,
                    dash: shape.dash,
                    label: shape.label.as_deref(),
                }
            }
            DxfItems::Native(items) => items[i],
        }
    }

    fn items(self) -> impl Iterator<Item = Item<'a>> {
        (0..self.len()).map(move |i| self.item(i))
    }

    fn layer(self, index: i32) -> PlanRef<'a> {
        self.layers.at(index)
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

    fn set_rgb(&mut self, key: &CStr, rgb: u32) {
        let hex = CString::new(format!("#{:06x}", rgb & 0xFF_FFFF)).unwrap_or_default();
        self.set_text(key, &hex);
    }

    /// Replace field `key` with an empty list and return it.
    fn array(&mut self, key: &CStr) -> Out<'_> {
        self.replace(key, json::Owned::empty_array());
        self.field(key)
    }

    fn push_num(&mut self, x: f64) {
        self.append_owned(json::Owned::number(x));
    }

    fn push_point(&mut self, p: V) {
        self.append_object().set_xy(p);
    }

    fn push_text(&mut self, s: &CStr) {
        self.append_owned(json::Owned::text(s));
    }
}

/* Joining runs of points */

/// One run of points to join with runs that share its end points.
struct Piece {
    shape: Option<json::Owned>,
    span: Range<usize>,
    index: i32,
    link: [usize; 2],
    used: bool,
}

impl Piece {
    fn new(shape: Option<json::Owned>, span: Range<usize>, index: i32) -> Self {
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
    mut emit: impl FnMut(Option<json::Owned>, &[V], bool),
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
    let entries = a.take_rows();
    let mut lines: Vec<Piece> = Vec::with_capacity(entries.len());
    let mut points: Vec<V> = Vec::with_capacity(entries.len() * 2);
    for (i, o) in entries.into_iter().enumerate() {
        let shape = o.view();
        let line = shape.field(c"p").count() == 4
            && shape.num(c"closed") == 0.0
            && shape.num(c"fill") == 0.0
            && shape.field(c"h").is_null();
        if line {
            let coordinate = |i| shape.field(c"p").at(i).scalar_number();
            let start = v(coordinate(0), coordinate(1));
            let end = v(coordinate(2), coordinate(3));
            if !equal_v(start, end) {
                let k = points.len();
                points.extend([start, end]);
                lines.push(Piece::new(Some(o), k..k + 2, i as i32));
                continue;
            }
        }
        a.append_owned(o);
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
            o.set_number(c"closed", 1.0);
        }
        a.append_owned(shape);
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
        let unit = if units.is_empty() {
            guess_unit(src.file)
        } else {
            drawing_unit(units)
        };
        let (scale, unit_id) = (unit.scale, unit.id.text());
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
            crate::dxf::dxf_item_bounds(&mut job.ext, e.e, e.vertices);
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
        s.set_number(c"l", index as f64);
        if e.rgb != crate::scene::parse_color(l.text(c"color").to_bytes(), true).unwrap_or(2039583)
        {
            s.set_rgb(c"c", e.rgb);
        }
        let dash = e.dash();
        if !dash.is_empty() && l.text(c"dash") != dash {
            s.set_text(c"dash", dash);
        }
        if e.weight >= 0 && e.weight as f64 != l.number(c"lw", -1.0) {
            s.set_number(c"lw", e.weight as f64);
        }
        s.set_text(c"t", kind);
        s
    }

    fn pack_arc(&mut self, out: &mut Out, e: Item, c: V, r: f64, end: f64, sweep: f64) {
        let mut o = self.pack_shape(out, e, c"ar");
        o.set_xy(self.packed_pos(c));
        o.set_number(c"r", round3(r * self.scale));
        o.set_number(c"a0", round5(-end));
        o.set_number(c"a1", round5(-end + sweep.abs()));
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
            o.set_number(c"closed", 1.0);
        }
        if e.fill {
            o.set_number(c"fill", 1.0);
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
                s.set_number(c"h", round3(e.height * self.scale));
                s.set_optional_text(c"s", e.label());
                if e.angle != 0.0 {
                    s.set_number(c"r", round5(-e.angle));
                }
                if e.align != 0 {
                    s.set_text(c"ha", if e.align == 1 { c"c" } else { c"r" });
                }
                if e.baseline != 0 {
                    s.set_text(c"va", if e.baseline == 1 { c"m" } else { c"t" });
                }
            } else if e.kind == IMPORT_CIRCLE {
                s.set_number(c"r", round3(e.radius * self.scale));
                if e.fill {
                    s.set_number(c"fill", 1.0);
                }
            }
            self.charge(s.len() + 1);
        }
    }

    /// The grouped drawing, or None when it is too large or invalid.
    fn pack_drawing(&mut self, key: Option<&CStr>, name: Option<&CStr>) -> Option<json::Owned> {
        if self.failed {
            return None;
        }
        let mut data = json::Owned::empty_object();
        let mut out = data.edit();
        out.set_number(c"v", 2.0);
        out.set_optional_text(c"id", key);
        out.set_optional_text(c"name", name);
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
                o.set_number(c"lw", l.num(c"lw"));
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
        out.set_number(c"count", self.count as f64);
        let size = mul(sub(self.ext.hi, self.ext.lo), self.scale);
        out.set_number(c"w", round3(size.x));
        out.set_number(c"h", round3(size.y));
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
    // SAFETY: the native owner supplies a live drawing and its initialized
    // arrays and strings. Each loan ends here, before returning the new tree.
    let Some(file) = (unsafe { file.as_ref() }) else {
        return null_mut();
    };
    let header = DxfHeader::from(file);
    let items: Vec<_> = unsafe { raw_slice(file.items, file.count) }
        .iter()
        .map(|e| {
            // SAFETY: these fields come from the same live drawing as the item.
            unsafe {
                Item {
                    e,
                    vertices: raw_slice(e.v, e.n),
                    dash: raw_text(e.dash).unwrap_or(c""),
                    label: raw_text(e.label),
                }
            }
        })
        .collect();
    let src = Source {
        file: &header,
        items: DxfItems::Native(&items),
        layers: unsafe { PlanRef::from_raw(file.layers) },
    };
    let mut job = Drawing::new(src, unsafe { PlanRef::from_raw(options) });
    if let Some(origin) = unsafe { origin.as_mut() } {
        *origin = job.origin;
    }
    let (key, name) = unsafe { (raw_text(key), raw_text(name)) };
    job.pack_drawing(key, name)
        .map_or(null_mut(), json::Owned::into_raw)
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
        let area = outline_area(pts).abs();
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
        let mut o = t.append_entity(c"points", None);
        o.set_point(c"p", p);
        o.set_number(c"z", height);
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

    fn terrain_data(&mut self, perimeter_empty: bool) -> json::Owned {
        let src = self.src;
        let capacity = src
            .items()
            .zip(&self.uses)
            .filter(|(e, &use_)| use_ == ELEVATION && e.mesh)
            .map(|(e, _)| e.vertices.len())
            .sum();
        let mut mesh: Vec<DxfVertex> = Vec::with_capacity(capacity);
        let mut t = json::Owned::empty_object();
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
                let mut o = out.append_entity(c"lines", None);
                o.array(c"pts");
                o.set_number(c"z", z);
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
            && perimeter_empty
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
        for item in values.take_rows() {
            list.append_owned(item);
        }
    }
}

fn apply_survey(plan: &mut Out, site: PlanRef, t: &mut json::Owned) {
    prepare_terrain(plan, site);
    let mut terrain = plan.field(c"terrain");
    let mut survey = t.edit();
    if let Some(perimeter) = survey.view().field(c"perimeter").duplicate() {
        terrain.replace(c"perimeter", perimeter);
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
        let mut o = self.staged.append_entity(collection, Some(self.level));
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
                o.set_number(c"weight", clamp(weight / 25.0, 0.25, 24.0));
            }
            if e.fill {
                o.set_rgb(c"fill", e.rgb);
            }
            if e.hatch {
                o.set_number(c"hatchAngle", -e.angle);
                o.set_number(c"hatchSpacing", e.spacing * self.job.scale);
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
            o.set_point(c"at", job.plan_pos(e.anchor));
            o.set_optional_text(c"text", e.label());
            o.set_number(c"size", e.height * scale);
            o.set_number(c"angle", -e.angle);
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
                o.set_number(c"rx", e.radius * scale);
                o.set_number(c"ry", e.height * scale);
                o.set_number(c"rot", -e.angle);
            } else if e.kind != IMPORT_POINT {
                o.set_number(c"r", e.radius * scale);
            }
        }
    }
}

/// Layer assignments other than the default CAD layer.
fn filtered_map(data: PlanRef, options: PlanRef) -> json::Owned {
    let map = options.field(c"layerMap");
    let mut filtered = json::Owned::empty_object();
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

struct PlacedDrawing {
    floor: i32,
    group: Option<i32>,
}

/// Decode directly into a detached plan. This uses the same editable
/// primitives and vertex limits as File > Import, without touching history.
pub(crate) fn detail_source(file: &DecodedDxf, units: &CStr) -> Option<json::Owned> {
    let mut drawing =
        json::Owned::from_bytes(br#"{"settings":{},"levels":[{"id":"detail","name":"Drawing"}]}"#)?;
    let mut options = json::Owned::empty_object();
    options.edit().set_text(c"mode", c"editable");
    options.edit().set_text(c"units", units);
    append_drawing(
        drawing.edit(),
        PlanRef::empty(),
        Source::decoded(file),
        c"Detail",
        options.view(),
        0,
        Bounds::default(),
    )?;
    Some(drawing)
}

/// Stage drawings, annotations and site geometry together. No Windows
/// messages are sent until the edit and every borrowed row have ended.
fn append_drawing(
    mut plan: Out,
    site: PlanRef,
    src: Source,
    name: &CStr,
    options: PlanRef,
    mut floor: i32,
    bounds: Bounds,
) -> Option<PlacedDrawing> {
    let target = plan.view().field(c"levels").at(floor);
    if target.is_null() {
        return None;
    }
    let level = target.id().to_owned();
    let mut job = Drawing::new(src, options);
    match options.text(c"placement") {
        placement if placement == c"beside" && bounds.valid => {
            job.at = v((bounds.hi.x + 120.5).floor(), (bounds.lo.y + 0.5).floor());
        }
        placement if placement == c"origin" || placement == c"beside" => job.at = v(0.0, 0.0),
        _ => {}
    }
    if !job.ext.valid || job.at.x.abs() > 1e10 || job.at.y.abs() > 1e10 {
        return None;
    }
    let terrain = plan.view().field(c"terrain");
    let mut survey = job.terrain_data(terrain.field(c"perimeter").count() == 0);
    if job.failed {
        return None;
    }
    if survey.view().count() != 0 && terrain.kind() == OBJECT {
        for key in [c"points", c"lines"] {
            if survey.view().has(key) && !matches!(terrain.field(key).kind(), NIL | ARRAY) {
                return None;
            }
        }
    }
    let mut group = None;
    if job.count == 0 {
        if survey.view().count() == 0 {
            return None;
        }
        let levels = plan.view().field(c"levels");
        floor = levels.child_index(first_site_floor(plan.view()).as_ptr().cast_mut())?;
    } else if options.is(c"mode", c"editable") {
        let mut staged = json::Owned::empty_object();
        let mut edit = Editable {
            job: &mut job,
            staged: staged.edit(),
            level: &level,
            objects: 0,
            vertices: 0,
        };
        for (index, item) in src.items().enumerate() {
            if edit.job.uses[index] == STORE {
                edit.item(item);
                if edit.job.failed {
                    return None;
                }
            }
        }
        if edit.objects == 0 {
            return None;
        }
        let keys = [c"cadShapes", c"annotations"];
        for key in keys {
            if staged.view().has(key) && !matches!(plan.view().field(key).kind(), NIL | ARRAY) {
                return None;
            }
        }
        for key in keys {
            move_items(&mut plan, &mut staged.edit(), key);
        }
    } else {
        let id = entity_name(b'c');
        let data = job.pack_drawing(Some(&id), Some(name))?;
        let map = filtered_map(data.view(), options);
        group = Some(plan.view().field(c"cadImports").count());
        let mut placed = place_group(&mut plan, data, &level, job.at, map)?;
        placed.set_text(c"name", &drawing_title(name));
    }
    if survey.view().count() != 0 {
        apply_survey(&mut plan, site, &mut survey);
    }
    Some(PlacedDrawing { floor, group })
}

/// # Safety
/// The editor grants exclusive access to the live drawing. The source
/// and options are independent of both the plan and the library.
unsafe fn apply_drawing(src: Source, name: &CStr, options: PlanRef) -> Option<PlacedDrawing> {
    // SAFETY: the plan stays read-only through floor lookup and measurement.
    let current = plan();
    let levels = unsafe { PlanRef::from_raw(current) }.field(c"levels");
    let level = options.text(c"levelId");
    let floor = if level.is_empty() {
        app().level.get()
    } else {
        levels.id_index(level)?
    };
    let target = levels.at(floor);
    if target.is_null() {
        return None;
    }
    let bounds = if options.is(c"placement", c"beside") {
        // SAFETY: layout reads the drawing and caches table sizes separately.
        unsafe { drawing_with_schedules(PlanRef::from_raw(current), Some(target.id())) }
    } else {
        Bounds::default()
    };
    // SAFETY: all plan reads have ended. The library is separate read-only data.
    let (plan, site) = unsafe {
        (
            Out::from_raw(current),
            PlanRef::from_raw(scene_library().data).field(c"site"),
        )
    };
    append_drawing(plan, site, src, name, options, floor, bounds)
}

impl PlacedDrawing {
    /// # Safety
    /// The caller owns the active editor and just completed this placement.
    unsafe fn select(self, mark: DrawingMark) -> Option<DrawingMark> {
        if !mark.current() {
            return None;
        }
        // SAFETY: capture only stable identities, before any callbacks.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = drawing.field(c"levels").at(self.floor);
        let floor = DrawingRow::capture(drawing, c"levels", level.as_ptr().cast_mut())?
            .on_floor(self.floor);
        let placed = if let Some(index) = self.group {
            let row = drawing.field(c"cadImports").at(index);
            Some(
                DrawingRow::capture(drawing, c"cadImports", row.as_ptr().cast_mut())?
                    .on_floor(self.floor),
            )
        } else {
            None
        };
        if self.floor != app().level.get() {
            // SAFETY: the index was resolved on the active drawing above.
            unsafe { change_floor(self.floor) };
        }
        let expected = mark.on_floor(self.floor);
        if !expected.current()
            || floor.locate(unsafe { PlanRef::from_raw(plan()) }) != Some(self.floor)
        {
            return None;
        }
        // SAFETY: no borrowed plan storage crosses the tool callback.
        unsafe { set_tool(SELECT_TOOL) };
        if !expected.current() {
            return None;
        }
        // SAFETY: resolve both rows again after the last message dispatch.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if floor.locate(drawing) != Some(self.floor) {
            return None;
        }
        let selected = match placed {
            Some(row) => drawing
                .field(c"cadImports")
                .at(row.locate(drawing)?)
                .as_ptr()
                .cast_mut(),
            None => null_mut(),
        };
        // SAFETY: the row is live or this clears selection. No messages are sent.
        unsafe { select_one(selected) };
        Some(expected)
    }
}

/// # Safety
/// `path` must be a terminated wide path, and the open plan must be live.
#[no_mangle]
pub unsafe extern "C" fn import_dxf(path: *mut u16) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: borrow the path only to read the input before editing.
    let Some(file) = DecodedDxf::read(unsafe { wide_units(path) }) else {
        return false;
    };
    let src = Source::decoded(&file);
    let mut options = json::Owned::empty_object();
    let mut o = options.edit();
    o.set_text(c"mode", c"editable");
    if src.file.units == 0 {
        o.set_text(c"units", c"in");
    }
    unsafe { apply_drawing(src, c"Drawing", options.view()) }.is_some()
}

/* Import dialog */

struct ImportOptions {
    file: DecodedDxf,
    layers: CadLayers,
    drawing: DrawingMark,
    view: ViewMark,
    initial: json::Owned,
    mapping: RefCell<Option<LayerForm>>,
    busy: Cell<bool>,
}

impl ImportOptions {
    fn current(&self) -> bool {
        self.drawing.current() && self.view.current()
    }

    fn apply_mapping(&self, target: &mut json::Owned) {
        if let Some(fields) = &*self.mapping.borrow() {
            fields.apply(target.edit());
        }
    }

    fn layer_form(&self) -> Option<LayerForm> {
        let mut options = self.initial.view().duplicate()?;
        self.apply_mapping(&mut options);
        Some(self.layers.form(CadMapping::New, options.view()))
    }
}

/// # Safety
/// The inspector supplies the registered window, changes and ticket.
/// No borrowed document or options data crosses the layer dialog.
unsafe extern "C" fn choose_layers(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<ImportOptions>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if !state.current() || state.busy.get() {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let Some((editable, layers)) = ui.edit(|edit| {
        (
            edit.view().is(c"mode", c"editable"),
            edit.view().flag(c"_layers"),
        )
    }) else {
        return;
    };
    ui.enable(c"join", !editable);
    if !layers || !ui.active() || !state.current() {
        return;
    }
    let Some(form) = state.layer_form() else {
        return;
    };
    // SAFETY: registration and the parent window are still current.
    if let Some(mapping) = unsafe { form.run(h) } {
        if ui.active() && state.current() {
            state.mapping.replace(Some(mapping));
        }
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

fn preview_shape(canvas: &mut SavedDc, view: DxfView, e: Item, budget: &mut i32) {
    let ink = gdi_color(cad_paper_color(e.rgb, e.fill, false));
    if e.kind == IMPORT_POINT || e.kind == IMPORT_LABEL {
        let tagPOINT { x, y } = preview_pos(view, e.anchor);
        canvas.line(
            tagPOINT {
                x: x.saturating_sub(2),
                y,
            },
            tagPOINT {
                x: x.saturating_add(3),
                y,
            },
            ink,
        );
        if e.kind == IMPORT_POINT {
            canvas.line(
                tagPOINT {
                    x,
                    y: y.saturating_sub(2),
                },
                tagPOINT {
                    x,
                    y: y.saturating_add(3),
                },
                ink,
            );
        }
        *budget -= 2;
        return;
    }
    let points = preview_points(view, e, *budget);
    if points.len() >= 3 && e.fill {
        canvas.polygon(&points, ink, ink);
    } else {
        canvas.polyline(&points, ink);
    }
    *budget -= i32::try_from(points.len()).unwrap_or(i32::MAX);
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

unsafe extern "C" fn dxf_preview(dc: *mut c_void, r: tagRECT, draft: *mut Json, ctx: *mut c_void) {
    let Some(state) = InspectorContext::<ImportOptions>::lookup(ctx) else {
        return;
    };
    if !state.current() {
        return;
    }
    let src = Source::decoded(&state.file);
    // SAFETY: the inspector owns draft through this call. Paint a private
    // snapshot so a nested layer edit cannot move or release its contents.
    let Some(mut snapshot) = (unsafe { PlanRef::from_raw(draft) }).duplicate() else {
        return;
    };
    state.apply_mapping(&mut snapshot);
    // SAFETY: the inspector lends this DC through the preview only.
    // A failed save leaves the entire drawing state untouched.
    let Some(mut canvas) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    // SAFETY: the registered drawing is current. No messages are dispatched
    // during the synchronous render, and no drawing data is retained.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    paint_import(&mut canvas, r, src, snapshot.view(), drawing);
}

fn paint_import(
    canvas: &mut SavedDc,
    mut r: tagRECT,
    src: Source,
    draft: PlanRef,
    drawing: PlanRef,
) {
    let job = Drawing::new(src, draft);
    let size = sub(job.ext.hi, job.ext.lo);
    let width = plan_length_text(drawing, size.x * job.scale);
    let height = plan_length_text(drawing, size.y * job.scale);
    let line = canvas.text_height().saturating_add(2);
    canvas.clear_window(r);
    let mut status = r;
    r.bottom = r
        .bottom
        .saturating_sub(line.saturating_mul(3))
        .saturating_sub(4);
    status.top = r.bottom;
    let mut budget = 60000;
    let mut converted = 0;
    let mut z = false;
    let w = r.right.saturating_sub(r.left);
    let h = r.bottom.saturating_sub(r.top);
    if job.ext.valid && h > 28 && w > 28 {
        let zoom =
            (f64::from(w - 22) / size.x.max(0.001)).min(f64::from(h - 22) / size.y.max(0.001));
        let view = DxfView {
            center: mul(add(job.ext.hi, job.ext.lo), 0.5),
            origin: v(
                (f64::from(r.left) + f64::from(r.right)) * 0.5,
                (f64::from(r.top) + f64::from(r.bottom)) * 0.5,
            ),
            zoom,
        };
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
                preview_shape(canvas, view, e, &mut budget);
            }
        }
    }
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
        width.as_bytes(),
        height.as_bytes(),
        job.count,
        converted,
        tip,
    );
    let mut caption = [0u16; 512];
    write_wide(&mut caption, &label);
    canvas.window_caption(status, &caption);
}

/// Initial import options and copies of only the layers used in the file.
fn drawing_defaults(src: Source, mut layers: Out, level: &CStr, beside: bool) -> json::Owned {
    let mut options = json::Owned::empty_object();
    let mut o = options.edit();
    o.set_text(c"units", guess_unit(src.file).id.text());
    o.set_text(c"levelId", level);
    o.set_text(c"mode", c"group");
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
        if let Some(copy) = l.duplicate() {
            layers.append_owned(copy);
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
fn contents_summary(file: &DxfHeader, layers: i32) -> CString {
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

/// Mark the unit declared by the drawing or estimated from its dimensions.
fn unit_choices(file: &DxfHeader) -> CString {
    const NAMES: [&str; 6] = [
        "Inches",
        "Feet",
        "Millimeters",
        "Centimeters",
        "Meters",
        "Yards",
    ];
    let guess = guess_unit(file);
    let mut text = Vec::with_capacity(128);
    for (i, (unit, unit_name)) in dxf_units.iter().zip(NAMES).enumerate() {
        if i != 0 {
            text.push(b'|');
        }
        text.extend_from_slice(unit.id.text().to_bytes());
        text.push(b'=');
        text.extend_from_slice(unit_name.as_bytes());
        if core::ptr::eq(unit, guess) {
            let note: &[u8] = if file.units == unit.code {
                b" (file units)"
            } else {
                b" (estimated)"
            };
            text.extend_from_slice(note);
        }
    }
    limited_text(text, 319)
}

/// Display name for the source drawing, bounded for the inspector.
fn source_name(path: &DrawingPath) -> CString {
    let name = String::from_utf16_lossy(path_leaf(path.units()));
    if name.len() >= 1024 {
        return c"Drawing".to_owned();
    }
    CString::new(name).unwrap_or_else(|_| c"Drawing".to_owned())
}

fn import_controls(
    name: &CStr,
    header: &DxfHeader,
    count: i32,
    drawing: PlanRef<'_>,
) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Drawing");
    fields
        .add(page, c"_file", wide_str!("Source file"), READ_FIELD)
        .options(name);
    fields
        .add(page, c"_contents", wide_str!("Contents"), READ_FIELD)
        .options(&contents_summary(header, count));
    fields
        .add(page, c"units", wide_str!("Drawing units"), CHOICE)
        .options(&unit_choices(header));
    let floor = fields.add(page, c"levelId", wide_str!("Floor"), CHOICE);
    if let Some(levels) = drawing.field(c"levels").duplicate() {
        floor.items(levels);
    }
    fields.add(page,c"placement",wide_str!("Placement"),CHOICE).options(c"beside=Beside existing plan|origin=Top left at plan origin|keep=Keep source coordinates");
    fields
        .add(page, c"mode", wide_str!("Import as"), CHOICE)
        .options(c"group=One movable drawing|editable=Editable CAD objects");
    fields
        .add(
            page,
            c"_layers",
            wide_str!("Layers and terrain"),
            ACTION_FIELD,
        )
        .options(c"Layer Mapping...");
    let page = wide_str!("Objects");
    fields
        .add(page, c"text", wide_str!("Text and labels"), CHECK_BOX)
        .initial(1.);
    fields
        .add(page, c"fills", wide_str!("Fills and hatches"), CHECK_BOX)
        .initial(1.);
    fields.add(page, c"points", wide_str!("Points"), CHECK_BOX);
    fields
        .add(
            page,
            c"join",
            wide_str!("Join lines in grouped drawing"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(page, c"_terrain", wide_str!("Terrain"), READ_FIELD)
        .options(c"Mapped survey data goes to the first floor.");
    fields
        .add(page, c"_limit", wide_str!("Editable objects"), READ_FIELD)
        .options(c"Up to 10,000 objects and 100,000 vertices.");
    fields
}

/// # Safety
/// Call on the editor thread with the open plan and main window live.
/// The converter, if present, is the application's selected DWG converter.
pub unsafe fn import_drawing_file(path: &DrawingPath, converter: Option<&DrawingPath>) -> i32 {
    let Some(drawing) = DrawingMark::capture() else {
        return -1;
    };
    let view = ViewMark::capture();
    let file = {
        let _cursor = WaitCursor::enter();
        match converter {
            Some(exe) => unsafe { decode_dwg(exe, path) },
            None => DecodedDxf::read(path.units()),
        }
    };
    let Some(file) = file else { return -1 };
    if !drawing.current() || !view.current() {
        return 0;
    }
    let name = source_name(path);
    let mut used = json::Owned::empty_array();
    // SAFETY: the current floor and drawing are read only during setup.
    let active = unsafe { PlanRef::from_raw(plan()) };
    let level = active.field(c"levels").at(app().level.get()).id();
    let beside = unsafe { drawing_with_schedules(active, Some(level)) }.valid;
    let mut options = drawing_defaults(Source::decoded(&file), used.edit(), level, beside);
    let mut fields = import_controls(&name, &file.header, used.view().count(), active);
    let layers = CadLayers::read(used.view(), PlanRef::empty());
    std::mem::drop(used);
    let Some(initial) = options.view().duplicate() else {
        return -1;
    };
    let state = Rc::new(ImportOptions {
        file,
        layers,
        drawing,
        view,
        initial,
        mapping: RefCell::new(None),
        busy: Cell::new(false),
    });
    let Some(registration) = InspectorContext::register(state.clone()) else {
        return 0;
    };
    let ui = Inspector {
        owner: app().main.get(),
        on_edit: Some(choose_layers),
        context: registration.token(),
        diagram: Some(dxf_preview),
        ..Default::default()
    };
    // SAFETY: inputs are owned by the form, registered state and private
    // options. No drawing row or stack pointer is used as callback data.
    let accepted = unsafe { fields.edit_using(wide_str!("Import Drawing"), &mut options, ui) };
    std::mem::drop(registration);
    if !accepted || !state.current() {
        return 0;
    }
    state.apply_mapping(&mut options);
    let _cursor = WaitCursor::enter();
    if !state.current() {
        return 0;
    }
    let Some(mark) = DrawingMark::capture() else {
        return 0;
    };
    // SAFETY: the dialog is closed, the source and options are private,
    // and state.current() confirmed the original editor is still active.
    let Some(placed) =
        (unsafe { apply_drawing(Source::decoded(&state.file), &name, options.view()) })
    else {
        return -2;
    };
    // SAFETY: the edit ended with the same drawing active and no callbacks.
    let selected = unsafe { placed.select(mark) };
    std::mem::drop(_cursor);
    i32::from(selected.is_some_and(DrawingMark::current))
}

/// # Safety
/// The input paths must be terminated, or null for an absent converter.
/// See import_drawing_file for editor and converter requirements.
#[no_mangle]
pub unsafe extern "C" fn import_drawing(path: *mut u16, exe: *mut u16) -> i32 {
    // SAFETY: detach both names before any dialog or cursor callback.
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return -1;
    };
    let converter = unsafe { DrawingPath::from_native(exe) };
    if !exe.is_null() && converter.is_none() {
        return -1;
    }
    unsafe { import_drawing_file(&path, converter.as_ref()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct File(DecodedDxf);
    impl File {
        fn parse(text: &str) -> Self {
            Self(DecodedDxf::decode(text.as_bytes()).expect("drawing should decode"))
        }
        fn source(&self) -> Source<'_> {
            Source::decoded(&self.0)
        }
    }

    fn tree(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).expect("valid JSON")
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
        let mut o = json::Owned::empty_object();
        o.edit().set_rgb(c"c", 0xFF0A0B0C);
        assert_eq!(o.view().text(c"c"), c"#0a0b0c");
    }

    #[test]
    fn imports_own_paths_and_preserve_the_utf8_filename_limit() {
        let path = |s: &str| DrawingPath::new(&s.encode_utf16().collect::<Vec<_>>()).unwrap();
        assert_eq!(
            source_name(&path(r"C:\CAD/floors\Café.dxf")).as_c_str(),
            c"Café.dxf"
        );
        assert_eq!(source_name(&path(&"x".repeat(1023))).count_bytes(), 1023);
        assert_eq!(source_name(&path(&"é".repeat(512))).as_c_str(), c"Drawing");
        let file = File::parse(ORDERED);
        let source = file.source();
        let first = source.item(0);
        assert!(first.e.v.is_null());
        assert_eq!(first.vertices.len(), 2);
        assert!(source
            .items()
            .all(|item| item.e.n == 0 && item.e.label.is_null()));
    }

    #[test]
    fn preview_restores_the_parent_text_and_background_settings() {
        let surface = MemorySurface::dib(200, 180).unwrap();
        let dc = surface.dc();
        let file = File::parse(ORDERED);
        let drawing = tree("{}");
        let draft = tree(r#"{"units":"in"}"#);
        let bounds = tagRECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 180,
        };
        // SAFETY: the test surface owns the DC throughout. Each setter
        // returns the previous setting, including after the preview.
        unsafe {
            SetBkMode(dc, 2);
            SetTextColor(dc, 0x624812);
            {
                let mut canvas = SavedDc::save(dc).unwrap();
                paint_import(
                    &mut canvas,
                    bounds,
                    file.source(),
                    draft.view(),
                    drawing.view(),
                );
            }
            assert_eq!(SetTextColor(dc, 0), 0x624812);
            assert_eq!(SetBkMode(dc, 1), 2);
        }
    }

    #[test]
    fn grouped_drawing_joins_lines_by_style() {
        let file = File::parse(ORDERED);
        let options = tree(r#"{"units":"in","join":true}"#);
        let mut drawing = Drawing::new(file.source(), options.view());
        let origin = drawing.origin;
        let data = drawing
            .pack_drawing(Some(c"key"), Some(c"Ordered"))
            .expect("drawing data");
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
        let data = Drawing::new(file.source(), separate.view())
            .pack_drawing(None, None)
            .expect("drawing data");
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
        let mut drawing = Drawing::new(file.source(), options.view());
        let origin = drawing.origin;
        let data = drawing
            .pack_drawing(Some(c"key"), Some(c"Curves"))
            .expect("drawing data");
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
        let t = job.terrain_data(true);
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
    fn rejected_placement_keeps_the_destination_unchanged() {
        let file = File::parse(ORDERED);
        let draft = tree(r#"{"units":"in","mode":"editable"}"#);
        let mut plan = tree(r#"{"levels":[{"id":"F"}],"cadShapes":{"damaged":1}}"#);
        let before = plan.view().stamp(0);
        for floor in [-1, 0, 1] {
            assert!(append_drawing(
                plan.edit(),
                PlanRef::empty(),
                file.source(),
                c"a.dxf",
                draft.view(),
                floor,
                Bounds::default()
            )
            .is_none());
            assert_eq!(plan.view().stamp(0), before);
        }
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
