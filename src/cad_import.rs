//! Imported CAD drawings: placing, repairing, layer mapping and drawing them.
//!
//! Plan data is read and edited through `PlanRef` and `PlanEdit`. Raw pointers
//! remain at the exported entry points, the visitor callback and the dialogs.
use crate::dxf::name_order;
use crate::scene::parse_color;
use crate::*;
use std::collections::HashSet;
use std::ffi::{CStr, CString};

/// Build the AutoCAD Color Index palette: ten fixed colors, 240 hue ramps and
/// six greys. Computed at compile time, so lookups need no lazy setup.
const fn build_palette() -> [u32; 256] {
    const PRIMARY: [u32; 10] = [
        0, 16711680, 16776960, 65280, 65535, 255, 16711935, 16777215, 8421504, 12632256,
    ];
    const LEVELS: [i32; 5] = [255, 204, 153, 127, 76];
    const GREY: [i32; 6] = [51, 91, 132, 173, 214, 255];
    let mut palette = [0u32; 256];
    let mut i = 0;
    while i < 10 {
        palette[i] = PRIMARY[i];
        i += 1;
    }
    let mut i: i32 = 10;
    while i < 250 {
        let hue = (i - 10) / 10;
        let value = LEVELS[((i % 10) / 2) as usize];
        let ramp = if hue % 8 <= 4 { hue % 8 } else { 8 - hue % 8 };
        let mid = if i % 2 != 0 {
            value * (4 + ramp) / 8
        } else {
            value * ramp / 4
        };
        let lo = if i % 2 != 0 { value / 2 } else { 0 };
        let parts = [value, mid, lo, lo, mid, value];
        let j = (hue / 4) as usize;
        palette[i as usize] =
            ((parts[j] << 16) | (parts[(j + 4) % 6] << 8) | parts[(j + 2) % 6]) as u32;
        i += 1;
    }
    let mut i = 0;
    while i < 6 {
        palette[250 + i] = (GREY[i] as u32) * 65793;
        i += 1;
    }
    palette
}

static PALETTE: [u32; 256] = build_palette();

#[no_mangle]
pub extern "C" fn cad_aci(index: i32) -> u32 {
    if index <= -256 || index >= 256 || index == 0 || index == 7 || index == -7 {
        return 2039583;
    }
    PALETTE[index.unsigned_abs() as usize]
}

/// Channel extremes of a packed RGB color as (lowest, highest).
fn spread(c: u32) -> (i32, i32) {
    let r = ((c >> 16) & 255) as i32;
    let g = ((c >> 8) & 255) as i32;
    let b = (c & 255) as i32;
    (r.min(g).min(b), r.max(g).max(b))
}

#[no_mangle]
pub extern "C" fn cad_nearest(c: u32, fill: bool) -> i32 {
    let (lo, hi) = spread(c);
    if hi <= 72 && hi - lo <= 24 {
        return 7;
    }
    if lo >= 245 {
        return if fill { 255 } else { 7 };
    }
    let r = ((c >> 16) & 255) as i32;
    let g = ((c >> 8) & 255) as i32;
    let b = (c & 255) as i32;
    let mut best = 7;
    let mut score = 1e20f64;
    for (i, &x) in PALETTE.iter().enumerate().skip(1) {
        if i == 7 {
            continue;
        }
        let rx = ((x >> 16) & 255) as i32;
        let rm = (rx + r) as f64 * 0.5;
        let dr = (rx - r) as f64;
        let dg = (((x >> 8) & 255) as i32 - g) as f64;
        let db = ((x & 255) as i32 - b) as f64;
        let d =
            (2.0 + rm / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - rm) / 256.0) * db * db;
        if d < score {
            score = d;
            best = i as i32;
        }
    }
    best
}

fn intensity(mut c: f64) -> f64 {
    c /= 255.0f64;
    return if c <= 0.03928f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

#[no_mangle]
pub extern "C" fn cad_paper_color(c: u32, fill: bool, mono: bool) -> u32 {
    let r = ((c >> 16) & 255) as f64;
    let g = ((c >> 8) & 255) as f64;
    let b = (c & 255) as f64;
    if mono {
        return if fill {
            (round(0.299 * r + 0.587 * g + 0.114 * b) as u32) * 65793
        } else {
            4013373
        };
    }
    if fill {
        return c;
    }
    let mut k = 1.0f64;
    for i in 0..12 {
        let lum = 0.2126 * intensity(r * k) + 0.7152 * intensity(g * k) + 0.0722 * intensity(b * k);
        if lum <= 0.45 {
            break;
        }
        if i == 0 {
            let (lo, hi) = spread(c);
            if hi - lo < 24 {
                return if lum > 0.75 { 2500134 } else { 5921370 };
            }
        }
        k *= 0.85;
    }
    ((round(r * k) as u32) << 16) | ((round(g * k) as u32) << 8) | (round(b * k) as u32)
}

/// The shared drawing data an imported object refers to.
pub(crate) fn imported_source<'a>(p: PlanRef<'a>, o: PlanRef<'_>) -> PlanRef<'a> {
    p.field(c"cadData").field(o.text(c"src"))
}

/// # Safety
/// Both nodes are readable. The drawing owns the returned source.
#[no_mangle]
pub unsafe extern "C" fn cad_source_data(p: *mut Json, o: *mut Json) -> *mut Json {
    unsafe { imported_source(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
        .as_ptr()
        .cast_mut()
}

fn imported_point(imp: PlanRef<'_>, mut local: V) -> V {
    if imp.flag(c"mirrorY") {
        local.y = -local.y;
    }
    return add(
        imp.xy(),
        rotate(
            mul(local, imp.number(c"scale", 1.0f64)),
            imp.num(c"rotation"),
        ),
    );
}

/// The corners of a placed drawing, starting at its origin. None without data.
pub(crate) fn imported_outline(p: PlanRef<'_>, o: PlanRef<'_>) -> Option<[V; 4]> {
    let d = imported_source(p, o);
    if d.is_null() {
        return None;
    }
    let size = v(d.num(c"w"), d.num(c"h"));
    Some([
        o.xy(),
        imported_point(o, v(size.x, 0.0)),
        imported_point(o, size),
        imported_point(o, v(0.0, size.y)),
    ])
}

/// # Safety
/// `p` and `o` must be null or live trees, and `q` must have room for four points.
#[no_mangle]
pub unsafe extern "C" fn import_outline(p: *mut Json, o: *mut Json, q: *mut V) -> bool {
    if q.is_null() {
        return false;
    }
    let Some(corners) = (unsafe { imported_outline(PlanRef::from_raw(p), PlanRef::from_raw(o)) })
    else {
        return false;
    };
    // SAFETY: the source views have expired, and the caller lends four slots.
    unsafe { q.cast::<[V; 4]>().write(corners) };
    true
}

/// # Safety
/// `p` and `o` must be null or live trees that do not change during the call.
#[no_mangle]
pub unsafe extern "C" fn imported_bounds(p: *mut Json, o: *mut Json) -> Bounds {
    unsafe { import_extent(PlanRef::from_raw(p), PlanRef::from_raw(o)) }
}

pub(crate) fn import_extent(plan: PlanRef<'_>, row: PlanRef<'_>) -> Bounds {
    let mut b = Bounds::default();
    let corners = imported_outline(plan, row);
    for corner in corners.into_iter().flatten() {
        grow(&mut b, corner);
    }
    b
}

/// Turn or scale a placed drawing whose corners are at `q`.
pub(crate) fn resize_placed(
    o: &mut PlanEdit<'_>,
    q: [V; 4],
    grip: i32,
    start: V,
    dest: V,
    shift: bool,
) -> bool {
    if grip == GRIP_ROTATE {
        let center: V = mul(add(q[0], q[2]), 0.5f64);
        let a: V = sub(start, center);
        let b: V = sub(dest, center);
        if length(a) < 1e-08f64 || length(b) < 1e-08f64 {
            return false;
        }
        let initial: f64 = o.view().num(c"rotation");
        let mut angle: f64 = initial + atan2(cross(a, b), dot(a, b));
        if !shift {
            angle = (floor((angle * 12.0f64) / 3.141592653589793f64 + 0.5f64)
                * 3.141592653589793f64)
                / 12.0f64;
        }
        o.set_xy(add(center, rotate(sub(q[0], center), angle - initial)));
        let angle = remainder(angle, 2.0f64 * 3.141592653589793f64);
        o.set_number(c"rotation", angle);
        return true;
    }
    if grip == GRIP_EDGE {
        let axis: V = sub(q[2], q[0]);
        if dot(axis, axis) < 1e-10f64 {
            return false;
        }
        let ratio: f64 = dot(sub(dest, q[0]), axis) / dot(axis, axis);
        let scale = o.view().num(c"scale") * ratio;
        o.set_number(c"scale", clamp(scale, 0.0001f64, 100000.0f64));
        return true;
    }
    false
}

/// # Safety
/// `o` must be null or a live, editable import.
#[no_mangle]
pub unsafe extern "C" fn resize_import(
    o: *mut Json,
    grip: i32,
    start: V,
    dest: V,
    shift: bool,
) -> bool {
    // SAFETY: the views end with the statement, before the edit starts, and
    // nothing else uses the import during the edit.
    unsafe {
        let Some(q) = imported_outline(PlanRef::from_raw(plan()), PlanRef::from_raw(o)) else {
            return false;
        };
        resize_placed(&mut PlanEdit::from_raw(o), q, grip, start, dest, shift)
    }
}

/// Older files stored white ink for dark paper. Change it to the usual near-black
/// once, and mark the data as upgraded.
fn upgrade_colors(data: &mut PlanEdit<'_>) {
    if data.view().num(c"v") >= 2.0 {
        return;
    }
    for (list, field, blank) in [(c"layers", c"color", true), (c"shapes", c"c", false)] {
        let mut items = data.field(list);
        for i in 0..items.view().count() {
            let color = items.view().at(i).text(field).to_bytes();
            if (blank && color.is_empty()) || color.eq_ignore_ascii_case(b"#ffffff") {
                items.at(i).set_text(field, c"#1f1f1f");
            }
        }
    }
    data.set_number(c"v", 2.0);
}

/// The rest of terminated text after `prefix`.
fn after<'a>(s: &'a CStr, prefix: &[u8]) -> Option<&'a CStr> {
    CStr::from_bytes_with_nul(s.to_bytes_with_nul().strip_prefix(prefix)?).ok()
}

/// The given name, or a default for an unnamed drawing.
fn drawing_name(name: &CStr) -> &CStr {
    if name.is_empty() {
        c"Drawing"
    } else {
        name
    }
}

/// Whether the import at `index` still has a drawing to show.
fn usable_import(p: PlanRef<'_>, index: i32, valid_level: bool, loading: bool) -> bool {
    let o = p.field(c"cadImports").at(index);
    let d = imported_source(p, o);
    d.kind() == OBJECT
        && d.field(c"shapes").kind() == ARRAY
        && d.field(c"layers").kind() == ARRAY
        && !o.text(c"src").is_empty()
        && (valid_level || loading)
}

/// Drop mappings to nothing or to a deleted user layer.
fn prune_layer_map(p: &mut PlanEdit<'_>, index: i32) {
    let map = p.view().field(c"cadImports").at(index).field(c"layerMap");
    if map.is_null() {
        return;
    }
    if map.kind() == OBJECT {
        for j in (0..map.count()).rev() {
            let view = p.view();
            let map = view.field(c"cadImports").at(index).field(c"layerMap");
            let target = map.at(j).as_text();
            let deleted = after(target, b"user:")
                .is_some_and(|id| view.field(c"userLayers").find_id(id).is_null());
            if target.is_empty() || deleted {
                let mut items = p.field(c"cadImports");
                items.at(index).field(c"layerMap").remove(j);
            }
        }
    }
    let map = p.view().field(c"cadImports").at(index).field(c"layerMap");
    if map.count() == 0 || map.kind() != OBJECT {
        p.field(c"cadImports").at(index).unset(c"layerMap");
    }
}

/// Repair imports after a load or edit, and release drawing data no longer used.
fn repair_imports(p: &mut PlanEdit<'_>, loading: bool) {
    let view = p.view();
    if view.field(c"cadImports").is_null() && view.field(c"cadData").is_null() {
        return;
    }
    let levels = view.field(c"levels");
    let floor = levels.children().find(|l| l.is(c"kind", c"floor"));
    let base = floor.unwrap_or(levels.at(0)).id().to_owned();
    let mut used: HashSet<CString> = HashSet::new();
    for i in (0..view.field(c"cadImports").count()).rev() {
        let view = p.view();
        let o = view.field(c"cadImports").at(i);
        let level = view.field(c"levels").find_id(o.text(c"levelId"));
        let valid_level = !level.is_null();
        if !usable_import(view, i, valid_level, loading) {
            p.field(c"cadImports").remove(i);
            continue;
        }
        let src = o.text(c"src").to_owned();
        let name = drawing_name(imported_source(view, o).text(c"name")).to_owned();
        if !used.contains(&src) {
            if loading {
                upgrade_colors(&mut p.field(c"cadData").field(&src));
            }
            used.insert(src);
        }
        let mut items = p.field(c"cadImports");
        let mut o = items.at(i);
        if o.view().id().is_empty() {
            // SAFETY: this edit has exclusive use of the import, and the call only
            // sets its ID.
            unsafe { assign_entity_id(o.as_mut_ptr(), c"cadImports".as_ptr().cast_mut()) };
        }
        if !valid_level {
            o.set_text(c"levelId", &base);
        }
        if o.view().text(c"name").is_empty() {
            o.set_text(c"name", &name);
        }
        let scale = o.view().num(c"scale");
        if scale <= 0.0 || scale > 100000.0 {
            o.set_number(c"scale", 1.0);
        }
        for key in [c"x", c"y", c"rotation"] {
            if o.view().field(key).kind() != NUMBER || fabs(o.view().num(key)) > 1e10 {
                o.set_number(key, 0.0);
            }
        }
        prune_layer_map(p, i);
    }
    let mut files = p.field(c"cadData");
    if files.view().kind() == OBJECT {
        for j in (0..files.view().count()).rev() {
            if !files
                .view()
                .at(j)
                .key()
                .is_some_and(|key| used.contains(key))
            {
                files.remove(j);
            }
        }
    }
    if files.view().kind() != OBJECT || files.view().count() == 0 {
        p.unset(c"cadData");
    }
    if p.view().field(c"cadImports").count() == 0 {
        p.unset(c"cadImports");
    }
}

/// # Safety
/// `p` must be null or a live, editable plan that nothing else is using.
#[no_mangle]
pub unsafe extern "C" fn normalize_imports(p: *mut Json, loading: bool) {
    // SAFETY: the caller provides exclusive use of the plan.
    repair_imports(&mut unsafe { PlanEdit::from_raw(p) }, loading);
}

#[no_mangle]
pub unsafe extern "C" fn place_import(
    p: *mut Json,
    data: *mut Json,
    level: *mut i8,
    pos: V,
    mapping: *mut Json,
) -> *mut Json {
    if data.is_null()
        || (*id(data)) == 0
        || find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null()
        || count(get(data, c"shapes".as_ptr().cast_mut())) == 0
        || count(get(data, c"layers".as_ptr().cast_mut())) == 0
        || count(get(p, c"cadImports".as_ptr().cast_mut())) >= 1024
    {
        return null_mut::<Json>();
    }
    let files: *mut Json = ensure(p, c"cadData".as_ptr().cast_mut(), OBJECT);
    if files.is_null() {
        return null_mut::<Json>();
    }
    let old: *mut Json = get(files, id(data));
    if !old.is_null() && old != data {
        let mut compare: Json = *old;
        compare.key = (*data).key;
        if json_stamp(0u64, &raw mut compare) != json_stamp(0u64, data) {
            return null_mut::<Json>();
        }
    }
    if old.is_null() {
        put(files, id(data), copy(data));
    }
    let o: *mut Json = create(p, c"cadImports".as_ptr().cast_mut(), level);
    setstr(o, c"src".as_ptr().cast_mut(), id(data));
    setstr(
        o,
        c"name".as_ptr().cast_mut(),
        if (*text(data, c"name".as_ptr().cast_mut()) as i32) != 0 {
            text(data, c"name".as_ptr().cast_mut())
        } else {
            c"Drawing".as_ptr().cast_mut()
        },
    );
    setxy(o, pos);
    setnum(o, c"rotation".as_ptr().cast_mut(), 0.0f64);
    setnum(o, c"scale".as_ptr().cast_mut(), 1.0f64);
    if count(mapping) != 0 {
        put(o, c"layerMap".as_ptr().cast_mut(), copy(mapping));
    }
    return o;
}

pub(crate) fn layer_hidden(o: PlanRef<'_>, name: &CStr) -> bool {
    o.field(c"hidden").children().any(|h| h.as_text() == name)
}

/// # Safety
/// `o` must be null or a live tree, and `name` must be terminated text.
#[no_mangle]
pub unsafe extern "C" fn cad_layer_hidden(o: *mut Json, name: *mut i8) -> bool {
    // SAFETY: the caller keeps both unchanged during the call.
    unsafe { layer_hidden(PlanRef::from_raw(o), CStr::from_ptr(name)) }
}

/// The plan layer an imported layer is drawn on.
fn mapped_layer<'a>(o: PlanRef<'a>, name: &CStr) -> &'a CStr {
    let mapped = o.field(c"layerMap").text(name);
    if mapped.is_empty() {
        c"cad-import"
    } else {
        mapped
    }
}

/// The distinct `cad:` layers that imports map to, in plan order.
fn created_layers<'a>(p: PlanRef<'a>) -> Vec<&'a CStr> {
    let mut used: HashSet<&CStr> = HashSet::new();
    p.field(c"cadImports")
        .children()
        .flat_map(|o| o.field(c"layerMap").children())
        .map(PlanRef::as_text)
        .filter(|&key| after(key, b"cad:").is_some_and(|name| !name.is_empty()))
        .filter(|&key| used.insert(key))
        .take(IMPORT_LAYER_LIMIT as usize)
        .collect()
}

/// # Safety
/// `p` must be null or a live plan. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn import_layers(p: *mut Json) -> *mut Json {
    let result = node(ARRAY);
    // SAFETY: the plan does not change during the call, and the new list is
    // separate from it.
    let (p, mut rows) = unsafe { (PlanRef::from_raw(p), PlanEdit::from_raw(result)) };
    for key in created_layers(p) {
        let mut row = rows.append_object();
        row.set_text(c"id", key);
        row.set_text(c"name", after(key, b"cad:").unwrap_or(c""));
        row.set_text(c"group", c"Imported CAD");
    }
    result
}

fn numeric(values: PlanRef<'_>, i: i32) -> f64 {
    clamp(values.at(i).as_number(0.0), -1e10, 1e10)
}

/// How one layer of an import is drawn. The pointers borrow the plan.
#[derive(Copy, Clone)]
struct CadDisplay<'a> {
    name: &'a CStr,
    mapped: &'a CStr,
    dash: &'a CStr,
    rgb: u32,
    weight: f64,
    on: bool,
}

/// Pass each drawable shape of an import to `visit` in plan coordinates. False
/// when the visitor stops or `remaining` runs out.
///
/// # Safety
/// `p` and `imp` must be null or live trees and `remaining` null or writable.
/// `visit` must accept `ctx`, and must not change or release the import or its
/// drawing data. Element pointers are only valid during each call.
#[no_mangle]
pub unsafe extern "C" fn visit_import(
    p: *mut Json,
    imp: *mut Json,
    displayed: bool,
    remaining: *mut i32,
    visit: Option<ImportVisitor>,
    ctx: *mut c_void,
) -> bool {
    let Some(visit) = visit else {
        return true;
    };
    // SAFETY: the plan is readable during setup. The callback may add
    // unrelated rows to it, so retain only the import and its source.
    let imported = unsafe { PlanRef::from_raw(imp) };
    let plan = unsafe { PlanRef::from_raw(p) };
    let data = imported_source(plan, imported).as_ptr().cast_mut();
    let forced = import_override(plan, imported).map(CStr::to_owned);
    let data = unsafe { PlanRef::from_raw(data) };
    let styles = display_styles(plan, data, imported, forced.as_deref(), displayed);
    walk_import(
        data,
        imported,
        &styles,
        |charge| {
            // SAFETY: any budget loan ends before a potentially nested callback.
            charge.allowed(unsafe { remaining.as_mut() })
        },
        |shape| {
            let mut element = shape.as_native();
            // SAFETY: points and strings are read-only for this synchronous call.
            unsafe { visit(ctx, &mut element) }
        },
    )
}

/// The display and exporter use identical horizontal and vertical alignment.
pub(crate) fn cad_alignment(source: PlanRef<'_>) -> (u32, i32) {
    let align = match source.text(c"ha").to_bytes() {
        b"c" => 6,
        b"r" => 2,
        _ => 0,
    };
    let base = match source.text(c"va").to_bytes() {
        b"t" => 2,
        b"m" => 1,
        _ => 0,
    };
    (align, base)
}

/// Split CR, LF and CRLF consistently. The display buffer holds 1023 bytes
/// and a terminator. Do not split a multibyte character at that boundary.
pub(crate) fn label_lines(label: &CStr) -> impl Iterator<Item = &[u8]> {
    let mut text = label.to_bytes();
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let end = text
            .iter()
            .position(|b| matches!(b, b'\r' | b'\n'))
            .unwrap_or(text.len());
        let (line, rest) = text.split_at(end);
        let rest = rest.strip_prefix(b"\r").unwrap_or(rest);
        text = rest.strip_prefix(b"\n").unwrap_or(rest);
        let mut bytes = end.min(1023);
        while bytes > 0 && line.get(bytes).is_some_and(|&b| b & 0xc0 == 0x80) {
            bytes -= 1;
        }
        Some(&line[..bytes])
    })
    .take(512)
}

/// Only paths have vertices. A borrowed path cannot outlive a visit because
/// the next path can reuse the same vertex buffer.
#[derive(Clone, Copy)]
pub(crate) enum ImportedGeometry<'a> {
    Path {
        points: &'a [V],
        hatch: Option<(f64, f64)>,
    },
    Curve {
        center: V,
        radius: f64,
        angle: f64,
        sweep: f64,
        full: bool,
    },
    Point {
        center: V,
        radius: f64,
    },
    Label {
        anchor: V,
        angle: f64,
        height: f64,
    },
}

pub(crate) struct ImportedShape<'a> {
    pub(crate) geometry: ImportedGeometry<'a>,
    pub(crate) source: PlanRef<'a>,
    pub(crate) owner: PlanRef<'a>,
    pub(crate) layer: &'a CStr,
    pub(crate) mapped: &'a CStr,
    pub(crate) dash: &'a CStr,
    pub(crate) color: u32,
    pub(crate) weight: f64,
    pub(crate) fill: bool,
    pub(crate) closed: bool,
}

impl ImportedShape<'_> {
    fn as_native(&self) -> ImportElement {
        let mut e = ImportElement {
            source: self.source.as_ptr().cast_mut(),
            owner: self.owner.as_ptr().cast_mut(),
            layer: self.layer.as_ptr().cast_mut(),
            mapped: self.mapped.as_ptr().cast_mut(),
            dash: self.dash.as_ptr().cast_mut(),
            color: self.color,
            weight: self.weight,
            closed: self.closed,
            fill: self.fill,
            ..Default::default()
        };
        match self.geometry {
            ImportedGeometry::Path { points, hatch } => {
                e.kind = IMPORT_PATH;
                e.points = points.as_ptr().cast_mut();
                // Paths come from pairs in a JSON array with an i32 count.
                e.n = points.len() as i32;
                if let Some((angle, spacing)) = hatch {
                    e.hatch = true;
                    e.angle = angle;
                    e.spacing = spacing;
                }
            }
            ImportedGeometry::Point { center, radius } => {
                e.kind = IMPORT_POINT;
                e.anchor = center;
                e.radius = radius;
            }
            ImportedGeometry::Label {
                anchor,
                angle,
                height,
            } => {
                e.kind = IMPORT_LABEL;
                e.anchor = anchor;
                e.angle = angle;
                e.height = height;
            }
            ImportedGeometry::Curve {
                center,
                radius,
                angle,
                sweep,
                full,
            } => {
                e.kind = if full { IMPORT_CIRCLE } else { IMPORT_ARC };
                e.anchor = center;
                e.radius = radius;
                e.angle = angle;
                e.sweep = sweep;
            }
        }
        e
    }
}

fn import_override<'a>(plan: PlanRef<'a>, imported: PlanRef<'_>) -> Option<&'a CStr> {
    if plan.field(c"objectLayers").count() == 0 {
        return None;
    }
    let (group, _) = entity_location(plan, imported)?;
    assigned_layer(plan, group, imported, Some(c""))
}

fn display_styles<'a>(
    plan: PlanRef<'_>,
    data: PlanRef<'a>,
    imported: PlanRef<'a>,
    forced: Option<&'a CStr>,
    displayed: bool,
) -> Vec<CadDisplay<'a>> {
    data.field(c"layers")
        .children()
        .map(|layer| {
            let name = layer.text(c"name");
            let mapped = forced.unwrap_or_else(|| mapped_layer(imported, name));
            CadDisplay {
                name,
                mapped,
                dash: layer.text(c"dash"),
                rgb: parse_color(layer.text(c"color").to_bytes(), true).unwrap_or(2039583),
                weight: layer.number(c"lw", -1.0),
                on: !displayed
                    || (!layer_hidden(imported, name) && layer_visible(plan, mapped, false)),
            }
        })
        .collect()
}

enum Charge {
    Check,
    Consume,
}

impl Charge {
    fn allowed(self, remaining: Option<&mut i32>) -> bool {
        let Some(left) = remaining else { return true };
        if *left <= 0 {
            return false;
        }
        if matches!(self, Self::Consume) {
            *left -= 1
        }
        true
    }
}

pub(crate) fn visit_drawing(
    plan: PlanRef<'_>,
    imported: PlanRef<'_>,
    displayed: bool,
    mut remaining: Option<&mut i32>,
    visit: impl FnMut(ImportedShape<'_>) -> bool,
) -> bool {
    let data = imported_source(plan, imported);
    let styles = display_styles(
        plan,
        data,
        imported,
        import_override(plan, imported),
        displayed,
    );
    walk_import(
        data,
        imported,
        &styles,
        |charge| charge.allowed(remaining.as_deref_mut()),
        visit,
    )
}

fn walk_import(
    data: PlanRef<'_>,
    imported: PlanRef<'_>,
    styles: &[CadDisplay<'_>],
    mut budget: impl FnMut(Charge) -> bool,
    mut visit: impl FnMut(ImportedShape<'_>) -> bool,
) -> bool {
    if styles.is_empty() {
        return true;
    }
    let rot = imported.num(c"rotation");
    let scale = imported.number(c"scale", 1.0);
    let sign = if imported.flag(c"mirrorY") { -1.0 } else { 1.0 };
    let origin = imported.xy();
    let x = rotate(v(scale, 0.0), rot);
    let y = mul(perp(x), sign);
    let mut points: Vec<V> = Vec::new();
    for s in data.field(c"shapes").children() {
        let index = s.num(c"l");
        if !index.is_finite() || index < 0.0 || index.fract() != 0.0 {
            continue;
        }
        let Some(&l) = styles.get(index as usize).filter(|l| l.on) else {
            continue;
        };
        if !budget(Charge::Check) {
            return false;
        }
        let set = |name: &CStr| s.num(name) == 1.0 || s.flag(name);
        let fill = set(c"fill");
        let kind = s.text(c"t").to_bytes();
        let geometry = if kind == b"pl" {
            let a = s.field(c"p");
            let count = a.count() / 2;
            if count < 2 {
                continue;
            }
            points.clear();
            points.extend((0..count).map(|k| {
                add(
                    origin,
                    add(mul(x, numeric(a, 2 * k)), mul(y, numeric(a, 2 * k + 1))),
                )
            }));
            let h = s.field(c"h");
            let hatch = (!fill && h.count() >= 2).then(|| {
                (
                    rot - (sign * numeric(h, 0) * std::f64::consts::PI) / 180.0,
                    0.01f64.max(scale * numeric(h, 1)),
                )
            });
            ImportedGeometry::Path {
                points: &points,
                hatch,
            }
        } else {
            let anchor = imported_point(imported, s.xy());
            if !anchor.x.is_finite()
                || !anchor.y.is_finite()
                || anchor.x.abs() > 1e14
                || anchor.y.abs() > 1e14
            {
                continue;
            }
            match kind {
                b"pt" => ImportedGeometry::Point {
                    center: anchor,
                    radius: 1.25 * scale.min(1.) + 0.25,
                },
                b"tx" => {
                    let angle = rot + sign * s.num(c"r");
                    let height = s.num(c"h") * scale;
                    if !(anchor.x + anchor.y + angle + height).is_finite() {
                        continue;
                    }
                    ImportedGeometry::Label {
                        anchor,
                        angle,
                        height,
                    }
                }
                b"ci" | b"ar" => {
                    let radius = s.num(c"r") * scale;
                    if !(radius > 0.0 && radius < 1e12) {
                        continue;
                    }
                    let turn = std::f64::consts::TAU;
                    let angle = rot + sign * s.num(c"a0");
                    let mut span = s.num(c"a1") - s.num(c"a0");
                    if span <= 0.0 {
                        span = span % turn + turn;
                    }
                    let sweep = sign * turn.min(span);
                    if !(anchor.x + anchor.y + angle + sweep).is_finite() {
                        continue;
                    }
                    ImportedGeometry::Curve {
                        center: anchor,
                        radius,
                        angle,
                        sweep,
                        full: kind == b"ci",
                    }
                }
                _ => continue,
            }
        };
        if !budget(Charge::Consume)
            || !visit(ImportedShape {
                geometry,
                source: s,
                owner: imported,
                layer: l.name,
                mapped: l.mapped,
                dash: if s.field(c"dash").is_null() {
                    l.dash
                } else {
                    s.text(c"dash")
                },
                color: parse_color(s.text(c"c").to_bytes(), true).unwrap_or(l.rgb),
                weight: s.number(c"lw", l.weight),
                fill,
                closed: set(c"closed"),
            })
        {
            return false;
        }
    }
    true
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ImportLayers {
    pub layout: DialogLayout,
    pub layers: *mut Json,
    pub shapes: *mut Json,
    pub draft: *mut Json,
    pub targets: *mut Json,
    pub mode: i32,
    pub updating: bool,
}
/// A plan layer that imported layers can be mapped to.
struct Target {
    id: CString,
    name: CString,
}

/// Every plan layer an import can use: "Imported CAD" first, then the rest by
/// name. `custom` holds the user's own layers, and `extra` the imported ones.
fn mapping_targets(built: PlanRef<'_>, custom: PlanRef<'_>, extra: PlanRef<'_>) -> Vec<Target> {
    let mut targets = vec![Target {
        id: c"cad-import".to_owned(),
        name: c"Imported CAD".to_owned(),
    }];
    for (list, prefix) in [(built, ""), (custom, "user:"), (extra, "")] {
        for o in list.children() {
            if o.is(c"id", c"cad-import") || o.is(c"id", c"walls-ghost") {
                continue;
            }
            let mut id = [prefix.as_bytes(), o.id().to_bytes()].concat();
            id.truncate(511);
            targets.push(Target {
                id: CString::new(id).unwrap_or_default(),
                name: o.text(c"name").to_owned(),
            });
        }
    }
    // Layers may share a name, and their order is visible in the list.
    crt_sort(&mut targets[1..], |a, b| name_order(&a.name, &b.name));
    targets
}

/// The mapping targets of the open plan.
unsafe fn plan_targets() -> Vec<Target> {
    let extra: *mut Json = import_layers(plan());
    // SAFETY: the catalog, plan and new list stay unchanged while they are read,
    // and no view is used after the list is released.
    let targets = mapping_targets(
        PlanRef::from_raw(scene_library().data).field(c"layers"),
        PlanRef::from_raw(plan()).field(c"userLayers"),
        PlanRef::from_raw(extra),
    );
    drop(extra);
    targets
}

/// The same targets as JSON rows for the dialog. The caller owns the result.
unsafe fn target_rows() -> *mut Json {
    let items: *mut Json = node(ARRAY);
    let targets = plan_targets();
    // SAFETY: nothing else refers to the new list yet.
    let mut rows = PlanEdit::from_raw(items);
    for target in &targets {
        let mut row = rows.append_object();
        row.set_text(c"name", &target.name);
        row.set_text(c"id", &target.id);
    }
    items
}

/// Map one imported layer to a plan layer. The default needs no entry.
fn map_layer(o: &mut PlanEdit<'_>, name: &CStr, key: &CStr) {
    if key == c"cad-import" {
        o.field(c"layerMap").unset(name);
        if o.view().field(c"layerMap").count() == 0 {
            o.unset(c"layerMap");
        }
        return;
    }
    if o.view().field(c"layerMap").kind() == NIL {
        o.replace_object(c"layerMap");
    }
    o.field(c"layerMap").set_text(name, key);
}

unsafe fn map_one(o: *mut Json, name: *mut i8, key: *mut i8) {
    // SAFETY: callers pass a live draft and terminated text from outside it.
    unsafe {
        map_layer(
            &mut PlanEdit::from_raw(o),
            CStr::from_ptr(name),
            CStr::from_ptr(key),
        )
    }
}

/// The target with the same name as an imported layer, ignoring case and space
/// around it, or else a new `cad:` layer.
fn matching_layer(targets: &[Target], name: &CStr) -> CString {
    let space = |b: &u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let mut trimmed = name.to_bytes();
    while let Some((_, rest)) = trimmed.split_first().filter(|(b, _)| space(b)) {
        trimmed = rest;
    }
    while let Some((_, rest)) = trimmed.split_last().filter(|(b, _)| space(b)) {
        trimmed = rest;
    }
    if let Some(target) = targets
        .iter()
        .find(|t| t.name.to_bytes().eq_ignore_ascii_case(trimmed))
    {
        return target.id.clone();
    }
    // Keep whole characters within the 511 byte limit on layer keys.
    let name = name.to_bytes();
    let mut key = b"cad:".to_vec();
    for chunk in name[..name.len().min(506)].utf8_chunks() {
        key.extend_from_slice(chunk.valid().as_bytes());
    }
    CString::new(key).unwrap_or_default()
}

/// Map every imported layer to `key`, or by name when it is null.
///
/// # Safety
/// `o` must be null or a live, editable tree. `layers` and `key` must be null or
/// live, unchanged during the call and not part of `o`'s layer map.
#[no_mangle]
pub unsafe extern "C" fn map_cad_layers(o: *mut Json, layers: *mut Json, key: *mut i8) {
    // SAFETY: the caller keeps `key` and `layers` separate from what is edited.
    let (key, layers, mut o) = unsafe {
        (
            (!key.is_null()).then(|| CStr::from_ptr(key)),
            PlanRef::from_raw(layers),
            PlanEdit::from_raw(o),
        )
    };
    let targets = if key.is_some() {
        Vec::new()
    } else {
        plan_targets()
    };
    o.unset(c"layerMap");
    for l in layers.children() {
        let name = l.text(c"name");
        match key {
            Some(key) => map_layer(&mut o, name, key),
            None => map_layer(&mut o, name, &matching_layer(&targets, name)),
        }
    }
}

const convert_titles: &[*mut u16; 3] = &[
    wide_ptr!("CAD objects"),
    wide_ptr!("Terrain perimeter"),
    wide_ptr!("Elevation data"),
];
const CONVERT_KEYS: [*mut i8; 3] = [
    c"".as_ptr().cast_mut(),
    c"perimeter".as_ptr().cast_mut(),
    c"elevation".as_ptr().cast_mut(),
];
/// What to convert a layer to, as an index in `CONVERT_KEYS`.
unsafe fn conversion(opts: *mut Json, name: *mut i8) -> i32 {
    // SAFETY: callers pass a live draft and terminated text.
    let (opts, name) = unsafe { (PlanRef::from_raw(opts), CStr::from_ptr(name)) };
    match opts.field(c"convert").text(name).to_bytes() {
        b"perimeter" => 1,
        b"elevation" => 2,
        _ => 0,
    }
}

unsafe fn layer_columns(h: *mut c_void, state: *mut ImportLayers) {
    let mut r: tagRECT = tagRECT::default();
    let l: *mut c_void = GetDlgItem(h, 13);
    GetClientRect(l, &raw mut r);
    let width: i32 = fmax(320.0f64, (r.right - 4) as f64) as i32;
    let extra: i32 = if (*state).mode == CAD_MAP_NEW {
        (width / 5)
    } else {
        0
    };
    if (*state).mode != CAD_MAP_WALLS {
        (SendMessageW(
            l,
            (4096 + 30) as u32,
            3u64,
            ((((((((((width - extra) / 3) as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        ) as i32);
    }
    if extra != 0 {
        (SendMessageW(
            l,
            (4096 + 30) as u32,
            4u64,
            ((((((((extra as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        ) as i32);
    }
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        0u64,
        (((((((((width
            - width / 8
            - width / 7
            - extra
            - (if (*state).mode != CAD_MAP_WALLS {
                ((width - extra) / 3)
            } else {
                0
            })) as u64)
            & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        1u64,
        (((((((((width / 8) as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        l,
        (4096 + 30) as u32,
        2u64,
        (((((((((width / 7) as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
}

unsafe fn layer_controls(h: *mut c_void, s: *mut ImportLayers) {
    let l: *mut c_void = GetDlgItem(h, 13);
    let i: i32 = (SendMessageW(
        l,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let mut count0: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < count((*s).layers) {
            if ((SendMessageW(l, (4096 + 44) as u32, k as u64, 61440i64) as u32) >> 12) - 1u32 != 0
            {
                count0 += 1;
            }
            k += 1;
        }
    }
    let mut label: [u16; 96] = [0; 96];
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of %d layers checked"),
        count0,
        count((*s).layers),
    );
    SetDlgItemTextW(h, 22, &raw mut label as *mut u16);
    EnableWindow(GetDlgItem(h, 16), (i >= 0) as i32);
    EnableWindow(GetDlgItem(h, 21), (i >= 0) as i32);
    if (*s).mode != CAD_MAP_PLACED {
        EnableWindow(GetDlgItem(h, 1), (count0 > 0) as i32);
    }
    if i < 0 || (*s).mode == CAD_MAP_WALLS {
        return;
    }
    let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
    // SAFETY: the draft and name stay unchanged while this key is in use.
    let key: *mut i8 = mapped_layer(PlanRef::from_raw((*s).draft), CStr::from_ptr(name))
        .as_ptr()
        .cast_mut();
    let mut n: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle2: while j < count((*s).targets) {
            if is(at((*s).targets, j), c"id".as_ptr().cast_mut(), key) {
                n = j;
                break 'cycle2;
            }
            j += 1;
        }
    }
    ((SendMessageW(GetDlgItem(h, 15), 334u32, n as u64, 0i64) as u32) as i32);
    ((SendMessageW(
        GetDlgItem(h, 20),
        334u32,
        conversion((*s).draft, name) as u64,
        0i64,
    ) as u32) as i32);
}

unsafe fn layer_cells(h: *mut c_void, s: *mut ImportLayers) {
    let l: *mut c_void = GetDlgItem(h, 13);
    (*s).updating = true;
    {
        let mut i: i32 = 0;
        while i < count((*s).layers) {
            {
                let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
                // SAFETY: the draft and name stay unchanged while this key is in use.
                let key: *mut i8 =
                    mapped_layer(PlanRef::from_raw((*s).draft), CStr::from_ptr(name))
                        .as_ptr()
                        .cast_mut();
                let target: *mut Json = find_id((*s).targets, key);
                let mut value: [u16; 512] = [0; 512];
                wide_source(
                    &mut value,
                    if !target.is_null() {
                        text(target, c"name".as_ptr().cast_mut())
                    } else {
                        (if strncmp(key, c"cad:".as_ptr().cast_mut(), 4usize) == 0 {
                            key.offset(4isize)
                        } else {
                            key
                        })
                    },
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 3;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(l, (4096 + 116) as u32, i as u64, &raw mut _macro_lvi as i64);
                }
                if (*s).mode == CAD_MAP_NEW {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 4;
                    _macro_lvi.pszText = convert_titles[conversion((*s).draft, name) as usize];
                    SendMessageW(l, (4096 + 116) as u32, i as u64, &raw mut _macro_lvi as i64);
                }
            }
            i += 1;
        }
    }
    (*s).updating = false;
    layer_controls(h, s);
}

/// How many shapes each of `n` layers holds.
fn layer_counts(shapes: PlanRef<'_>, n: i32) -> Vec<i32> {
    let mut counts = vec![0; n.max(0) as usize];
    for shape in shapes.children() {
        let index = shape.num(c"l");
        if index >= 0.0 && index < n as f64 {
            counts[index as usize] += 1;
        }
    }
    counts
}

unsafe fn fill_layer_list(h: *mut c_void, s: *mut ImportLayers) {
    let list: *mut c_void = GetDlgItem(h, 13);
    (*s).updating = true;
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((32 | 16384) | 65536) | 4) as i64,
    ) as u32);
    let mut titles: [*mut u16; 5] = [
        wide_ptr!("DXF layer"),
        wide_ptr!("Entities"),
        wide_ptr!("Color"),
        wide_ptr!("Plan layer"),
        wide_ptr!("Convert to"),
    ];
    let nc: i32 = if (*s).mode == CAD_MAP_NEW {
        5
    } else {
        (if (*s).mode == CAD_MAP_WALLS { 3 } else { 4 })
    };
    {
        let mut i: i32 = 0;
        while i < nc {
            {
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: ((4 | 2) | 1) as u32,
                    fmt: if i == 1 { 1 } else { 0 },
                    cx: 75,
                    pszText: titles[i as usize],
                    ..Default::default()
                };
                (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
            }
            i += 1;
        }
    }
    if (*s).mode == CAD_MAP_WALLS {
        SetWindowTextW(h, wide_ptr!("CAD to Walls"));
        SetDlgItemTextW(
            h,
            10,
            wide_ptr!("Check the layers that contain wall lines."),
        );
        {
            let mut i: i32 = 14;
            while i <= 18 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
    } else if (*s).mode == CAD_MAP_NEW {
        SetWindowTextW(h, wide_ptr!("Import CAD Layers"));
        SetDlgItemTextW(
            h,
            10,
            wide_ptr!("Check layers to import. Select rows to map or convert them."),
        );
    }
    if (*s).mode != CAD_MAP_NEW {
        {
            let mut i: i32 = 19;
            while i <= 21 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
    }
    // SAFETY: the dialog's layers and shapes stay unchanged while it is open.
    let counts = layer_counts(PlanRef::from_raw((*s).shapes), count((*s).layers));
    let mut value: [u16; 512] = [0; 512];
    {
        let mut i: i32 = 0;
        while i < count((*s).layers) {
            {
                let source: *mut Json = at((*s).layers, i);
                let name: *mut i8 = text(source, c"name".as_ptr().cast_mut());
                wide_source(&mut value, name);
                let mut row: tagLVITEMW = tagLVITEMW {
                    mask: 1u32,
                    iItem: i,
                    pszText: &raw mut value as *mut u16,
                    ..Default::default()
                };
                (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut row as i64) as i32);
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if !cad_layer_hidden((*s).draft, name) {
                        2
                    } else {
                        1
                    }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    if !get(source, c"count".as_ptr().cast_mut()).is_null() {
                        (clamp(
                            num(source, c"count".as_ptr().cast_mut()),
                            0.0f64,
                            10000000.0f64,
                        ) as i32)
                    } else {
                        counts[i as usize]
                    },
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                write_wide(&mut value, PlanRef::from_raw(source).text(c"color"));
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count((*s).targets) {
            {
                write_wide(
                    &mut value,
                    PlanRef::from_raw(at((*s).targets, i)).text(c"name"),
                );
                ((SendMessageW(
                    GetDlgItem(h, 15),
                    323u32,
                    0u64,
                    (&raw mut value as *mut u16) as i64,
                ) as u32) as i32);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut u16; 3]>() / size_of::<*mut u16>()) as i32)) {
            ((SendMessageW(
                GetDlgItem(h, 20),
                323u32,
                0u64,
                convert_titles[i as usize] as i64,
            ) as u32) as i32);
            i += 1;
        }
    }
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
    }
    layer_columns(h, s);
    (*s).updating = false;
    if (*s).mode != CAD_MAP_WALLS {
        layer_cells(h, s);
    } else {
        layer_controls(h, s);
    }
}

unsafe extern "C" fn layer_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut ImportLayers = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ImportLayers);
    if msg == 272u32 {
        s = lp as *mut ImportLayers;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static anchors: [DialogAnchor; 15] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 11,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 13,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        (*s).layout = dialog_layout(h, &anchors);
        fill_layer_list(h, s);
        return 1i64;
    }
    if s.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*s).layout, msg, wp, lp) {
        if msg == 5u32 {
            layer_columns(h, s);
        }
        return 1i64;
    }
    if (*s).updating {
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom == 13u64
            && (*n).code == (-101i32 as u32)
            && ((*(lp as *mut tagNMLISTVIEW)).uChanged & 8u32) != 0
        {
            layer_controls(h, s);
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let list: *mut c_void = GetDlgItem(h, 13);
    if cmd == 1 || cmd == 2 {
        if cmd == 1 {
            if IsWindowEnabled(GetDlgItem(h, 1)) == 0 {
                return 1i64;
            }
            let hidden: *mut Json = node(ARRAY);
            {
                let mut i: i32 = 0;
                while i < count((*s).layers) {
                    if ((SendMessageW(list, (4096 + 44) as u32, i as u64, 61440i64) as u32) >> 12)
                        - 1u32
                        == 0
                    {
                        push(
                            hidden,
                            string_value(text(at((*s).layers, i), c"name".as_ptr().cast_mut())),
                        );
                    }
                    i += 1;
                }
            }
            put((*s).draft, c"hidden".as_ptr().cast_mut(), hidden);
        }
        EndDialog(h, cmd as i64);
    } else if cmd == 11 || cmd == 12 {
        (*s).updating = true;
        {
            let mut i: i32 = 0;
            while i < count((*s).layers) {
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if cmd == 11 { 2 } else { 1 }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                i += 1;
            }
        }
        (*s).updating = false;
        layer_controls(h, s);
    } else if cmd == 16 || cmd == 17 || cmd == 18 || cmd == 21 {
        let plan_index: i32 = (SendMessageW(GetDlgItem(h, 15), 327u32, 0u64, 0i64) as u32) as i32;
        let cv: i32 = (SendMessageW(GetDlgItem(h, 20), 327u32, 0u64, 0i64) as u32) as i32;
        let key: *mut i8 = id(at((*s).targets, plan_index));
        if cmd == 17 || cmd == 18 {
            map_cad_layers(
                (*s).draft,
                (*s).layers,
                if cmd == 17 { key } else { null_mut::<i8>() },
            );
        } else {
            {
                let mut i: i32 = (SendMessageW(
                    list,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
                while i >= 0 {
                    {
                        let name: *mut i8 = text(at((*s).layers, i), c"name".as_ptr().cast_mut());
                        if cmd == 16 && (*key as i32) != 0 {
                            map_one((*s).draft, name, key);
                        }
                        if (cmd == 21
                            && cv >= 0
                            && cv < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32))
                        {
                            if cv != 0 {
                                setstr(
                                    ensure((*s).draft, c"convert".as_ptr().cast_mut(), OBJECT),
                                    name,
                                    CONVERT_KEYS[cv as usize],
                                );
                                {
                                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                                    _macro_lvi.stateMask = 61440u32;
                                    _macro_lvi.state = (((if true { 2 } else { 1 }) << 12) as u32);
                                    SendMessageW(
                                        list,
                                        (4096 + 43) as u32,
                                        i as u64,
                                        &raw mut _macro_lvi as i64,
                                    );
                                }
                            } else {
                                unset(get((*s).draft, c"convert".as_ptr().cast_mut()), name);
                            }
                        }
                    }
                    i = (SendMessageW(
                        list,
                        (4096 + 12) as u32,
                        i as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32);
                }
            }
        }
        layer_cells(h, s);
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn edit_import_layers(
    owner: *mut c_void,
    layers: *mut Json,
    shapes: *mut Json,
    options: *mut Json,
    mode: i32,
) -> bool {
    if count(layers) == 0 {
        return false;
    }
    if count(layers) > IMPORT_LAYER_LIMIT {
        notice(wide_ptr!("This drawing exceeds the 4,096 layer limit."));
        return false;
    }
    let draft: *mut Json = copy(options);
    let mut s: ImportLayers = ImportLayers {
        layers: layers,
        shapes: shapes,
        draft: draft,
        targets: target_rows(),
        mode: mode,
        ..Default::default()
    };
    let ok: bool = native_dialog(
        app().instance.get(),
        (218u16 as u64) as *mut u16,
        owner,
        layer_dialog,
        &raw mut s as i64,
    ) == 1i64;
    if ok {
        let mut fields: [*mut i8; 3] = [
            c"hidden".as_ptr().cast_mut(),
            c"layerMap".as_ptr().cast_mut(),
            c"convert".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while i
                < (if mode == CAD_MAP_NEW {
                    3
                } else {
                    (if mode == CAD_MAP_PLACED { 2 } else { 1 })
                })
            {
                {
                    let v0: *mut Json = get(draft, fields[i as usize]);
                    if count(v0) != 0 {
                        put(options, fields[i as usize], copy(v0));
                    } else {
                        unset(options, fields[i as usize]);
                    }
                }
                i += 1;
            }
        }
    }
    drop(s.targets);
    drop(draft);
    return ok;
}

unsafe extern "C" fn drawing_options(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let draft: *mut Json = ctx as *mut Json;
    if flag(changes, c"_layers".as_ptr().cast_mut()) {
        let d: *mut Json = cad_source_data(plan(), draft);
        edit_import_layers(
            h,
            get(d, c"layers".as_ptr().cast_mut()),
            get(d, c"shapes".as_ptr().cast_mut()),
            draft,
            CAD_MAP_PLACED,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn import_specification(o: *mut Json) -> bool {
    if o.is_null() || get(o, c"src".as_ptr().cast_mut()).is_null() {
        return false;
    }
    let d: *mut Json = cad_source_data(plan(), o);
    if d.is_null() {
        return false;
    }
    let draft: *mut Json = copy(o);
    let mut details: [i8; 160] = [0; 160];
    let mut w: [i8; 64] = [0; 64];
    let mut h: [i8; 64] = [0; 64];
    let mut size: [i8; 148] = [0; 148];
    let mut source: [i8; 512] = [0; 512];
    plan_length(
        &raw mut w as *mut i8,
        num(d, c"w".as_ptr().cast_mut()) * num(o, c"scale".as_ptr().cast_mut()),
        plan(),
    );
    plan_length(
        &raw mut h as *mut i8,
        num(d, c"h".as_ptr().cast_mut()) * num(o, c"scale".as_ptr().cast_mut()),
        plan(),
    );
    snprintf(
        &raw mut size as *mut i8,
        size_of::<[i8; 148]>(),
        c"%s x %s".as_ptr().cast_mut(),
        &raw mut w as *mut i8,
        &raw mut h as *mut i8,
    );
    format_utf8!(
        ((&raw mut source) as *mut i8),
        size_of::<[i8; 512]>(),
        c"%.465s (%.32s)".as_ptr().cast_mut(),
        text(d, c"name".as_ptr().cast_mut()),
        text(d, c"units".as_ptr().cast_mut())
    );
    snprintf(
        &raw mut details as *mut i8,
        size_of::<[i8; 160]>(),
        c"%.0f entities on %d layers".as_ptr().cast_mut(),
        number(
            d,
            c"count".as_ptr().cast_mut(),
            count(get(d, c"shapes".as_ptr().cast_mut())) as f64,
        ),
        count(get(d, c"layers".as_ptr().cast_mut())),
    );
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"levelId".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: get(plan(), c"levels".as_ptr().cast_mut()),
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Left"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -100000000.0f64,
            max: 100000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -100000000.0f64,
            max: 100000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -36000i32 as f64,
            max: 36000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"scale".as_ptr().cast_mut(),
            label: wide_ptr!("Scale"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0001f64,
            max: 10000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"mono".as_ptr().cast_mut(),
            label: wide_ptr!("Monochrome"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"_layers".as_ptr().cast_mut(),
            label: wide_ptr!("DXF layers"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Layer Mapping...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Drawing"),
            path: c"_walls".as_ptr().cast_mut(),
            label: wide_ptr!("Convert to walls after OK"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_source".as_ptr().cast_mut(),
            label: wide_ptr!("Source"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut source as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_size".as_ptr().cast_mut(),
            label: wide_ptr!("Placed size"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut size as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Contents"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut details as *mut i8,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("CAD Drawing"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: app().main.get(),
        ..Default::default()
    };
    ui.on_edit = Some(drawing_options);
    ui.context = draft as *mut c_void;
    if inspect_settings(&raw mut ui) {
        let convert: bool = flag(draft, c"_walls".as_ptr().cast_mut());
        unset(draft, c"_walls".as_ptr().cast_mut());
        if (*text(draft, c"name".as_ptr().cast_mut())) == 0 {
            setstr(
                draft,
                c"name".as_ptr().cast_mut(),
                text(o, c"name".as_ptr().cast_mut()),
            );
        }
        let angle: f64 =
            num(draft, c"rotation".as_ptr().cast_mut()) - num(o, c"rotation".as_ptr().cast_mut());
        if fabs(angle) > 1e-10f64 {
            let mut q: [V; 4] = [V::default(); 4];
            if import_outline(plan(), o, &raw mut q as *mut V) {
                let arm: V = mul(sub(q[2], q[0]), 0.5f64);
                setxy(draft, add(xy(draft), sub(arm, rotate(arm, angle))));
            }
        }
        let mut index: i32 = app().level.get();
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if is(draft, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    index = i;
                }
                i += 1;
            }
        }
        if json_stamp(0u64, draft) != json_stamp(0u64, o) {
            unset(o, c"layerMap".as_ptr().cast_mut());
            unset(o, c"hidden".as_ptr().cast_mut());
            merge_fields(o, draft);
            changed(true);
        }
        if index != app().level.get() {
            change_floor(index);
            select_one(find_id(
                get(plan(), c"cadImports".as_ptr().cast_mut()),
                id(draft),
            ));
            update_ui();
        }
        if (convert as i32) != 0 && !app().sel.get().is_null() {
            edit_command(CAD_WALLS);
        }
    }
    drop(draft);
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_known_colors() {
        assert_eq!(cad_aci(1), 0xff0000);
        assert_eq!(cad_aci(-5), 0x0000ff);
        assert_eq!(cad_aci(10), 0xff0000);
        assert_eq!(cad_aci(250), 51 * 65793);
        assert_eq!(cad_aci(255), 0xffffff);
        for bad in [0, 7, -7, 256, -256] {
            assert_eq!(cad_aci(bad), 2039583);
        }
    }

    #[test]
    fn nearest_color_round_trips_primaries() {
        assert_eq!(cad_nearest(0xff0000, false), 1);
        assert_eq!(cad_nearest(0x0000ff, false), 5);
        assert_eq!(cad_nearest(0x101010, false), 7);
        assert_eq!(cad_nearest(0xffffff, true), 255);
        assert_eq!(cad_nearest(0xffffff, false), 7);
    }

    #[test]
    fn paper_color_darkens_light_ink() {
        assert_eq!(cad_paper_color(0x123456, true, false), 0x123456);
        assert_eq!(cad_paper_color(0xffffff, false, true), 4013373);
        assert_eq!(cad_paper_color(0xffffff, true, true), 0xffffff);
        assert_eq!(cad_paper_color(0xffffff, false, false), 2500134);
        assert_eq!(cad_paper_color(0x000080, false, false), 0x000080);
        let dark = cad_paper_color(0xffff00, false, false);
        assert!(dark != 0xffff00 && (dark & 0xff) == 0);
    }

    /// A parsed tree that frees itself.
    struct Doc(*mut Json);

    impl Doc {
        fn new(text: &str) -> Self {
            let mut bytes = CString::new(text).unwrap().into_bytes_with_nul();
            // SAFETY: parse reads the text before its terminator and returns a new tree.
            let root = unsafe { parse(bytes.as_mut_ptr().cast(), bytes.len() - 1) };
            assert!(!root.is_null(), "valid JSON");
            Self(root)
        }

        fn view(&self) -> PlanRef<'_> {
            // SAFETY: this guard owns the tree, and edits borrow it exclusively.
            unsafe { PlanRef::from_raw(self.0) }
        }

        fn edit(&mut self) -> PlanEdit<'_> {
            // SAFETY: as above.
            unsafe { PlanEdit::from_raw(self.0) }
        }
    }

    impl Drop for Doc {
        fn drop(&mut self) {
            // SAFETY: the guard is the only owner.
            unsafe { crate::drop(self.0) }
        }
    }

    #[test]
    fn outlines_mirrored_and_turned_drawings() {
        let mut p = Doc::new(
            r#"{"cadData":{"d":{"w":10,"h":4}},"cadImports":[
                {"src":"d","x":1,"y":2,"scale":2,"mirrorY":true},{"src":"gone"}]}"#,
        );
        let imports = p.view().field(c"cadImports");
        let q = imported_outline(p.view(), imports.at(0)).unwrap();
        assert_eq!(
            q.map(|p| (p.x, p.y)),
            [(1.0, 2.0), (21.0, 2.0), (21.0, -6.0), (1.0, -6.0)]
        );
        assert!(imported_outline(p.view(), imports.at(1)).is_none());
        let mut root = p.edit();
        let mut items = root.field(c"cadImports");
        let mut o = items.at(0);
        assert!(resize_placed(
            &mut o,
            q,
            GRIP_EDGE,
            q[2],
            v(11.0, -2.0),
            false
        ));
        assert!((o.view().num(c"scale") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn repairs_imports_and_drops_unused_data() {
        let mut p = Doc::new(
            r##"{"levels":[{"id":"L0","kind":"site"},{"id":"L1","kind":"floor"}],
            "userLayers":[{"id":"mine"}],
            "cadData":{"a":{"name":"Site","layers":[{"name":"0"},{"color":"#FFFFFF"}],
                "shapes":[{"c":"#ffffff"},{}]},"spare":{}},
            "cadImports":[{"id":"i1","src":"a","levelId":"old","x":"bad","scale":0,
                "layerMap":{"A":"user:mine","B":"user:gone","C":"","D":"walls"}},
                {"id":"i2","src":"missing","levelId":"L1"},
                {"src":"a","levelId":"L1","name":"Kept","scale":3,"layerMap":{"B":"user:gone"}}]}"##,
        );
        repair_imports(&mut p.edit(), true);
        let root = p.view();
        let imports = root.field(c"cadImports");
        assert_eq!(imports.count(), 2);
        let first = imports.at(0);
        assert_eq!(first.text(c"levelId"), c"L1");
        assert_eq!(first.text(c"name"), c"Site");
        assert_eq!((first.num(c"scale"), first.num(c"x")), (1.0, 0.0));
        assert_eq!(first.field(c"x").kind(), NUMBER);
        let map = first.field(c"layerMap");
        assert_eq!(map.count(), 2);
        assert_eq!((map.text(c"A"), map.text(c"D")), (c"user:mine", c"walls"));
        let second = imports.at(1);
        assert!(!second.id().is_empty());
        assert_eq!((second.text(c"name"), second.num(c"scale")), (c"Kept", 3.0));
        assert!(second.field(c"layerMap").is_null());
        assert_eq!(root.field(c"cadData").count(), 1);
        let data = root.field(c"cadData").field(c"a");
        assert_eq!(data.num(c"v"), 2.0);
        for i in 0..2 {
            assert_eq!(data.field(c"layers").at(i).text(c"color"), c"#1f1f1f");
        }
        assert_eq!(data.field(c"shapes").at(0).text(c"c"), c"#1f1f1f");
        assert!(data.field(c"shapes").at(1).field(c"c").is_null());

        // Outside a load, an import whose floor is gone is removed with its data.
        p.edit().field(c"levels").remove(1);
        repair_imports(&mut p.edit(), false);
        assert!(p.view().field(c"cadImports").is_null());
        assert!(p.view().field(c"cadData").is_null());
    }

    #[test]
    fn maps_layers_by_name() {
        let built = Doc::new(
            r#"[{"id":"walls","name":"walls"},{"id":"cad-import","name":"x"},
                {"id":"walls-ghost","name":"y"},{"id":"doors","name":"Doors"}]"#,
        );
        let custom = Doc::new(r#"[{"id":"u1","name":"Deck"}]"#);
        let extra = Doc::new(r#"[{"id":"cad:Beam","name":"Beam"}]"#);
        let targets = mapping_targets(built.view(), custom.view(), extra.view());
        let ids: Vec<&CStr> = targets.iter().map(|t| &*t.id).collect();
        assert_eq!(
            ids,
            [c"cad-import", c"cad:Beam", c"user:u1", c"doors", c"walls"]
        );
        assert_eq!(&*matching_layer(&targets, c" \tWALLS\r\n"), c"walls");
        assert_eq!(&*matching_layer(&targets, c"deck"), c"user:u1");
        assert_eq!(&*matching_layer(&targets, c" New "), c"cad: New ");
        // A character cut by the length limit is dropped whole.
        let long = CString::new(format!("{}\u{e9}", "x".repeat(505))).unwrap();
        assert_eq!(matching_layer(&targets, &long).count_bytes(), 4 + 505);

        let mut o = Doc::new("{}");
        map_layer(&mut o.edit(), c"A", c"walls");
        map_layer(&mut o.edit(), c"A", c"cad:A");
        assert_eq!(mapped_layer(o.view(), c"A"), c"cad:A");
        assert_eq!(mapped_layer(o.view(), c"B"), c"cad-import");
        map_layer(&mut o.edit(), c"A", c"cad-import");
        assert!(o.view().field(c"layerMap").is_null());
    }

    #[test]
    fn lists_created_layers_once() {
        let p = Doc::new(
            r#"{"cadImports":[{"layerMap":{"1":"cad:B","2":"cad:","3":"walls","4":7}},{},
                {"layerMap":{"1":"cad:A","2":"cad:B"}}]}"#,
        );
        assert_eq!(created_layers(p.view()), [c"cad:B", c"cad:A"]);
        let hidden = Doc::new(r#"{"hidden":["Walls","Notes"]}"#);
        assert!(layer_hidden(hidden.view(), c"Notes"));
        assert!(!layer_hidden(hidden.view(), c"notes"));
        let shapes = Doc::new(r#"[{"l":0},{"l":1},{"l":1},{"l":2},{"l":-1},{}]"#);
        assert_eq!(layer_counts(shapes.view(), 2), [2, 2]);
    }

    #[test]
    fn imported_paths_keep_only_complete_pairs_and_stop_at_the_visitor() {
        let plan = Doc::new(
            r#"{"cadData":{"d":{"layers":[{"name":"A"}],"shapes":[
            {"l":0,"t":"pl","p":[0,1,2,3,4],"h":[90,0]},
            {"l":0,"t":"pt"}]}},"cadImports":[{"src":"d"}]}"#,
        );
        let row = plan.view().field(c"cadImports").at(0);
        let mut left = 2;
        assert!(!visit_drawing(
            plan.view(),
            row,
            true,
            Some(&mut left),
            |shape| {
                let ImportedGeometry::Path { points, hatch } = shape.geometry else {
                    panic!("expected path")
                };
                assert_eq!(points.len(), 2);
                assert_eq!(points[1].y, 3.0);
                assert_eq!(hatch, Some((-std::f64::consts::FRAC_PI_2, 0.01)));
                false
            }
        ));
        assert_eq!(left, 1);
        assert!(!visit_drawing(
            plan.view(),
            row,
            false,
            Some(&mut 0),
            |_| panic!("budget exhausted")
        ));
    }

    #[test]
    fn visits_shapes_in_plan_coordinates() {
        let p = Doc::new(
            r##"{"cadData":{"d":{"layers":[{"name":"A","color":"#102030"}],"shapes":[
                {"l":0,"t":"pl","p":[0,0,1,2,"x",3]},{"l":1,"t":"pt"},{"l":0.5,"t":"pt"},
                {"l":0,"t":"pl","p":[0,0]},{"l":0,"t":"ci","r":0},{"l":0,"t":"??"},
                {"l":0,"t":"pt","x":3,"y":4,"c":"#f00"},{"l":0,"t":"pt"}]}},
                "cadImports":[{"src":"d","x":10,"y":20,"scale":2}]}"##,
        );
        let visit = |remaining: &mut i32| {
            let mut rows = Vec::new();
            let imp = p.view().field(c"cadImports").at(0);
            let complete = visit_drawing(p.view(), imp, false, Some(remaining), |shape| {
                let (kind, points) = match shape.geometry {
                    ImportedGeometry::Point { center, .. } => {
                        (IMPORT_POINT, vec![(center.x, center.y)])
                    }
                    ImportedGeometry::Path { points, .. } => {
                        (IMPORT_PATH, points.iter().map(|p| (p.x, p.y)).collect())
                    }
                    _ => panic!("only valid paths and points should reach the visitor"),
                };
                rows.push((kind, shape.color, points));
                true
            });
            (complete, rows)
        };
        let mut remaining = 5;
        let (complete, rows) = visit(&mut remaining);
        assert!(complete);
        assert_eq!(remaining, 2);
        assert_eq!(
            rows,
            [
                (
                    IMPORT_PATH,
                    0x102030,
                    vec![(10.0, 20.0), (12.0, 24.0), (10.0, 26.0)]
                ),
                (IMPORT_POINT, 0xff0000, vec![(16.0, 28.0)]),
                (IMPORT_POINT, 0x102030, vec![(10.0, 20.0)]),
            ]
        );
        let (complete, rows) = visit(&mut 1);
        assert!(!complete);
        assert_eq!(rows.len(), 1);
    }
}

#[test]
fn imported_labels_keep_empty_lines_and_whole_characters() {
    let lines: Vec<_> = label_lines(c"a\r\nb\rc\n\nd\n").collect();
    assert_eq!(lines, [b"a".as_slice(), b"b", b"c", b"", b"d"]);
    let label = CString::new(format!("{}é\nz", "x".repeat(1022))).unwrap();
    let lines: Vec<_> = label_lines(&label).collect();
    assert_eq!(lines[0].len(), 1022);
    assert_eq!(lines[1], b"z");
    let long = CString::new("x\n".repeat(513)).unwrap();
    assert_eq!(label_lines(&long).count(), 512);
}
