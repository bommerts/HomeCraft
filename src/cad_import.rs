//! Imported CAD drawings: placing, repairing, layer mapping and drawing them.
//!
//! Plan data is read and edited through `PlanRef` and `PlanEdit`. Raw pointers
//! remain at the exported entry points, the visitor callback and the dialogs.
use crate::dxf::name_order;
use crate::scene::parse_color;
use crate::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::rc::Rc;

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
            o.set_text(c"id", &entity_name(b'c'));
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

/// Everything that must be read before changing the drawing. A native
/// caller can pass a source, name or layer map from inside this same plan.
struct Placement {
    level: CString,
    key: CString,
    title: CString,
    insert_file: bool,
}

impl Placement {
    fn check(plan: PlanRef, data: PlanRef, level: &CStr) -> Option<Self> {
        let items = plan.field(c"cadImports");
        let files = plan.field(c"cadData");
        let key = data.id();
        if key.is_empty()
            || plan.field(c"levels").find_id(level).is_null()
            || data.field(c"shapes").count() == 0
            || data.field(c"layers").count() == 0
            || items.count() >= 1024
            || !matches!(items.kind(), NIL | ARRAY)
            || !matches!(files.kind(), NIL | OBJECT)
        {
            return None;
        }
        let existing = files.field(key);
        if !existing.is_null() && !existing.same_value(data) {
            return None;
        }
        Some(Self {
            level: level.to_owned(),
            key: key.to_owned(),
            title: drawing_name(data.text(c"name")).to_owned(),
            insert_file: existing.is_null(),
        })
    }

    fn place<'a>(
        self,
        plan: &'a mut PlanEdit<'_>,
        data: Option<json::Owned>,
        pos: V,
        mapping: Option<json::Owned>,
    ) -> Option<PlanEdit<'a>> {
        if self.insert_file {
            let file = data?;
            plan.ensure_object(c"cadData").replace(&self.key, file);
        }
        plan.ensure_array(c"cadImports");
        let mut row = plan.append_entity(c"cadImports", Some(&self.level));
        row.set_text(c"src", &self.key);
        row.set_text(c"name", &self.title);
        row.set_xy(pos);
        row.set_number(c"rotation", 0.0);
        row.set_number(c"scale", 1.0);
        if let Some(map) = mapping.filter(|map| map.view().count() != 0) {
            row.replace(c"layerMap", map);
        }
        Some(row)
    }
}

/// Move the decoded data directly into the drawing. Later placements of
/// the same file share the stored geometry and have separate layer maps.
pub(crate) fn place_group<'a>(
    plan: &'a mut PlanEdit<'_>,
    data: json::Owned,
    level: &CStr,
    pos: V,
    mapping: json::Owned,
) -> Option<PlanEdit<'a>> {
    let slot = Placement::check(plan.view(), data.view(), level)?;
    slot.place(plan, Some(data), pos, Some(mapping))
}

/// # Safety
/// The caller lends a live editable drawing, readable trees (or null)
/// and a terminated level name. The returned placement belongs to the plan.
#[no_mangle]
pub unsafe extern "C" fn place_import(
    p: *mut Json,
    data: *mut Json,
    level: *mut i8,
    pos: V,
    mapping: *mut Json,
) -> *mut Json {
    if level.is_null() {
        return null_mut();
    }
    // SAFETY: the caller supplies readable inputs. End all shared borrows
    // before adding either a new source file or another placement.
    let (slot, file, map) = unsafe {
        let data = PlanRef::from_raw(data);
        let Some(slot) = Placement::check(PlanRef::from_raw(p), data, CStr::from_ptr(level)) else {
            return null_mut();
        };
        let file = if slot.insert_file {
            data.duplicate()
        } else {
            None
        };
        let map = PlanRef::from_raw(mapping);
        let map = if map.count() != 0 {
            map.duplicate()
        } else {
            None
        };
        (slot, file, map)
    };
    // SAFETY: only detached data is used during this exclusive edit.
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    slot.place(&mut drawing, file, pos, map)
        .map_or(null_mut(), |mut row| row.as_mut_ptr())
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
    // SAFETY: the drawing stays unchanged while its layer keys are read.
    imported_layer_rows(unsafe { PlanRef::from_raw(p) }).into_raw()
}

pub(crate) fn imported_layer_rows(p: PlanRef<'_>) -> json::Owned {
    let mut result = json::Owned::empty_array();
    let mut rows = result.edit();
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CadMapping {
    Placed,
    New,
    Walls,
}

impl CadMapping {
    fn fields(self) -> &'static [&'static CStr] {
        match self {
            Self::Placed => &[c"hidden", c"layerMap"],
            Self::New => &[c"hidden", c"layerMap", c"convert"],
            Self::Walls => &[c"hidden"],
        }
    }

    fn widths(self, client: i32) -> [i32; 5] {
        let width = client.saturating_sub(4).max(320);
        let conversion = if self == Self::New { width / 5 } else { 0 };
        let plan = if self == Self::Walls {
            0
        } else {
            (width - conversion) / 3
        };
        [
            width - width / 8 - width / 7 - conversion - plan,
            width / 8,
            width / 7,
            plan,
            conversion,
        ]
    }
}

struct LayerSource {
    name: CString,
    color: CString,
    count: i32,
}

/// Keep no references to the source drawing while a nested window is open.
/// Counts are computed once. The geometry may contain millions of points.
#[derive(Clone)]
pub(crate) struct CadLayers {
    rows: std::rc::Rc<[LayerSource]>,
    too_many: bool,
}

impl CadLayers {
    /// Only paths without a hatch can become wall lines. A drawing's
    /// ordinary layer counts may include arcs, labels and other objects.
    pub(crate) fn wall_paths(layers: PlanRef<'_>, counts: &[i32]) -> Self {
        let rows = layers
            .children()
            .zip(counts)
            .filter(|(_, count)| **count > 0)
            .map(|(layer, &count)| LayerSource {
                name: layer.text(c"name").to_owned(),
                color: layer.text(c"color").to_owned(),
                count,
            })
            .collect();
        Self {
            rows,
            too_many: false,
        }
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &CStr> {
        self.rows.iter().map(|row| row.name.as_c_str())
    }

    pub(crate) fn read(layers: PlanRef<'_>, shapes: PlanRef<'_>) -> Self {
        let n = layers.count();
        if !(1..=IMPORT_LAYER_LIMIT).contains(&n) {
            return Self {
                rows: Default::default(),
                too_many: n > IMPORT_LAYER_LIMIT,
            };
        }
        let counts = layer_counts(shapes, n);
        let rows = layers
            .children()
            .zip(counts)
            .map(|(row, count)| LayerSource {
                name: row.text(c"name").to_owned(),
                color: row.text(c"color").to_owned(),
                count: if row.has(c"count") {
                    clamp(row.num(c"count"), 0., 10000000.) as i32
                } else {
                    count
                },
            })
            .collect();
        Self {
            rows,
            too_many: false,
        }
    }

    pub(crate) fn form(&self, mode: CadMapping, options: PlanRef<'_>) -> LayerForm {
        let mut draft = json::Owned::empty_object();
        for key in mode.fields() {
            draft.edit().copy_field(options, key);
        }
        LayerForm {
            layers: self.clone(),
            draft,
            mode,
            targets: Vec::new(),
            layout: DialogLayout::default(),
        }
    }
}

pub(crate) struct LayerForm {
    layers: CadLayers,
    draft: json::Owned,
    mode: CadMapping,
    targets: Vec<Target>,
    layout: DialogLayout,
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

fn plan_targets(lib: PlanRef<'_>, plan: PlanRef<'_>) -> Vec<Target> {
    let extra = imported_layer_rows(plan);
    mapping_targets(
        lib.field(c"layers"),
        plan.field(c"userLayers"),
        extra.view(),
    )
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
    // Resolve names and copy the mapping key before taking an exclusive
    // loan of the destination. The destination may itself be in the plan.
    let key = (!key.is_null()).then(|| unsafe { CStr::from_ptr(key) }.to_owned());
    let targets = if key.is_none() && (editor_available() || rendering_copy()) {
        unsafe {
            plan_targets(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        }
    } else {
        Vec::new()
    };
    let names: Vec<_> = unsafe { PlanRef::from_raw(layers) }
        .children()
        .map(|l| l.text(c"name").to_owned())
        .collect();
    // SAFETY: no views into the destination remain.
    map_all(
        unsafe { PlanEdit::from_raw(o) },
        names.iter().map(CString::as_c_str),
        key.as_deref(),
        &targets,
    );
}

fn map_all<'a>(
    mut draft: PlanEdit<'_>,
    names: impl Iterator<Item = &'a CStr>,
    key: Option<&CStr>,
    targets: &[Target],
) {
    draft.unset(c"layerMap");
    for name in names {
        match key {
            Some(key) => map_layer(&mut draft, name, key),
            None => map_layer(&mut draft, name, &matching_layer(targets, name)),
        }
    }
}

const CONVERSIONS: [(&CStr, &[u16]); 3] = [
    (c"", wide_str!("CAD objects")),
    (c"perimeter", wide_str!("Terrain perimeter")),
    (c"elevation", wide_str!("Elevation data")),
];

fn conversion(options: PlanRef<'_>, name: &CStr) -> usize {
    let selected = options.field(c"convert").text(name);
    CONVERSIONS
        .iter()
        .position(|(key, _)| *key == selected)
        .unwrap_or(0)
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

impl LayerForm {
    fn columns(&self, list: ReportList<'_>) {
        let Some(width) = list.client_width() else {
            return;
        };
        for (index, pixels) in self.mode.widths(width).into_iter().enumerate() {
            if pixels > 0 {
                list.column_width(index, pixels);
            }
        }
    }

    fn controls(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let rows = &self.layers.rows;
        let checked = (0..rows.len())
            .filter(|&i| list.row_checked(i as i32))
            .count();
        let text = format!("{checked} of {} layers checked", rows.len());
        let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
        window.child_text(22, &wide);
        let selected = list.selected().and_then(|i| rows.get(i as usize));
        window.enable_child(16, selected.is_some());
        window.enable_child(21, selected.is_some());
        if self.mode != CadMapping::Placed {
            window.enable_child(1, checked > 0);
        }
        let Some(row) = selected.filter(|_| self.mode != CadMapping::Walls) else {
            return;
        };
        let mapped = mapped_layer(self.draft.view(), &row.name);
        let target = self
            .targets
            .iter()
            .position(|t| t.id.as_c_str() == mapped)
            .unwrap_or(0);
        window.select_combo(15, target as i32);
        window.select_combo(20, conversion(self.draft.view(), &row.name) as i32);
    }

    fn cells(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        if self.mode != CadMapping::Walls {
            for (i, row) in self.layers.rows.iter().enumerate() {
                let mapped = mapped_layer(self.draft.view(), &row.name);
                let name = self
                    .targets
                    .iter()
                    .find(|t| t.id.as_c_str() == mapped)
                    .map(|t| t.name.as_c_str())
                    .unwrap_or_else(|| after(mapped, b"cad:").unwrap_or(mapped));
                let mut wide = [0; 512];
                write_wide(&mut wide, name);
                list.set_cell(i as i32, 3, &wide);
                if self.mode == CadMapping::New {
                    let index = conversion(self.draft.view(), &row.name);
                    list.set_cell(i as i32, 4, CONVERSIONS[index].1);
                }
            }
        }
        self.controls(window, list);
    }

    fn fill(&self, window: DialogWindow<'_>, list: ReportList<'_>) -> Option<()> {
        list.configure_checks(false);
        let name = wide_str!("DXF layer");
        let count = wide_str!("Entities");
        let color = wide_str!("Color");
        let mapped = wide_str!("Plan layer");
        let ok = match self.mode {
            CadMapping::Walls => {
                window.title(wide_str!("CAD to Walls"));
                window.child_text(10, wide_str!("Check the layers that contain wall lines."));
                for id in 14..=18 {
                    window.hide_child(id);
                }
                list.fixed_columns([name, count, color], [75; 3], &[1])
            }
            CadMapping::New => {
                window.title(wide_str!("Import CAD Layers"));
                window.child_text(
                    10,
                    wide_str!("Check layers to import. Select rows to map or convert them."),
                );
                list.fixed_columns(
                    [name, count, color, mapped, wide_str!("Convert to")],
                    [75; 5],
                    &[1],
                )
            }
            CadMapping::Placed => list.fixed_columns([name, count, color, mapped], [75; 4], &[1]),
        };
        if !ok {
            return None;
        }
        if self.mode != CadMapping::New {
            for id in 19..=21 {
                window.hide_child(id);
            }
        }
        for (index, row) in self.layers.rows.iter().enumerate() {
            let mut name = [0; 512];
            let mut color = [0; 512];
            write_wide(&mut name, &row.name);
            write_wide(&mut color, &row.color);
            let count: Vec<_> = row.count.to_string().encode_utf16().chain([0]).collect();
            let i = list.insert([&name, &count, &color], 0)?;
            if i as usize != index {
                return None;
            }
            list.check_row(i, !layer_hidden(self.draft.view(), &row.name));
        }
        let labels: Vec<_> = self
            .targets
            .iter()
            .map(|target| {
                let mut wide = [0; 512];
                write_wide(&mut wide, &target.name);
                wide[..=wide_content(&wide).len()].to_vec()
            })
            .collect();
        window.combo(15, labels.iter().map(Vec::as_slice), -1)?;
        window.combo(20, CONVERSIONS.iter().map(|(_, title)| *title), -1)?;
        list.focus_row(0);
        self.columns(list);
        self.cells(window, list);
        list.live().then_some(())
    }

    fn change(&mut self, cmd: i32, window: DialogWindow<'_>, list: ReportList<'_>) {
        let key = window
            .combo_index(15)
            .and_then(|i| self.targets.get(i as usize))
            .map(|t| t.id.as_c_str());
        let convert = window
            .combo_index(20)
            .and_then(|i| CONVERSIONS.get(i as usize));
        let rows = &self.layers.rows;
        let mut draft = self.draft.edit();
        if cmd == 17 || cmd == 18 {
            if cmd == 17 && key.is_none() {
                return;
            }
            let fixed = if cmd == 17 { key } else { None };
            map_all(
                draft,
                rows.iter().map(|row| row.name.as_c_str()),
                fixed,
                &self.targets,
            );
        } else {
            for index in list.selections() {
                let Some(row) = rows.get(index as usize) else {
                    break;
                };
                if cmd == 16 {
                    if let Some(target) = key.filter(|k| !k.is_empty()) {
                        map_layer(&mut draft, &row.name, target);
                    }
                } else if let Some((value, _)) = convert {
                    if value.is_empty() {
                        draft.field(c"convert").unset(&row.name);
                    } else {
                        draft.ensure_object(c"convert").set_text(&row.name, value);
                        list.check_row(index, true);
                    }
                }
            }
        }
        self.cells(window, list);
    }

    /// # Safety
    /// Only the layer dialog supplies these messages and notification payloads.
    /// The form dispatcher prevents recursive access during control updates.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        static ANCHORS: [DialogAnchor; 15] = [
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

        let Some(list) = (unsafe { ReportList::attach(window, 13) }) else {
            if msg == 272 {
                window.end(false);
            }
            return 0;
        };
        if msg == 272 {
            self.layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
            if self.fill(window, list).is_none() {
                window.end(false);
            }
            return 1;
        }
        if unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) } {
            if msg == 5 {
                self.columns(list);
            }
            return 1;
        }
        if msg == 78 {
            // SAFETY: use the original WM_NOTIFY payload only for its sender.
            if matches!(unsafe { list.event(wp, lp) }, Some(ReportEvent::Changed)) {
                self.controls(window, list);
            }
            return 0;
        }
        if msg != 273 || !list.live() {
            return 0;
        }
        let cmd = (wp & 0xffff) as i32;
        match cmd {
            1 => {
                if !window.child_enabled(1) {
                    return 1;
                }
                let hidden = self
                    .layers
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !list.row_checked(*i as i32))
                    .map(|(_, row)| row.name.as_c_str());
                self.draft.edit().set_strings(c"hidden", hidden);
                window.end(list.live());
            }
            2 => window.end(false),
            11 | 12 => {
                for i in 0..self.layers.rows.len() {
                    list.check_row(i as i32, cmd == 11);
                }
                self.controls(window, list);
            }
            16..=18 if self.mode != CadMapping::Walls => self.change(cmd, window, list),
            21 if self.mode == CadMapping::New => self.change(cmd, window, list),
            _ => return 0,
        }
        1
    }

    /// # Safety
    /// The owner is null or a live window on the editor thread. No view
    /// into the editor or enclosing inspector is held during the modal loop.
    pub(crate) unsafe fn run(mut self, owner: *mut c_void) -> Option<Self> {
        if !editor_available() {
            return None;
        }
        if self.layers.too_many {
            unsafe { notice(wide_ptr!("This drawing exceeds the 4,096 layer limit.")) };
            return None;
        }
        if self.layers.rows.is_empty() {
            return None;
        }
        let mark = DrawingMark::capture();
        if self.mode != CadMapping::Walls {
            self.targets = unsafe {
                plan_targets(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(plan()),
                )
            };
        }
        // SAFETY: resource 218 has the checked report, combos and the
        // controls described by the static layout in message.
        let (result, state) = unsafe { run_form(owner, 218, self, Self::message) };
        (result == 1 && mark == DrawingMark::capture()).then_some(state)
    }

    pub(crate) fn apply(&self, mut options: PlanEdit<'_>) {
        for name in self.mode.fields() {
            let value = self.draft.view().field(name);
            if value.count() == 0 {
                options.unset(name);
            } else {
                options.copy_value(name, value);
            }
        }
    }
}

/// # Safety
/// The owner is null or an editor window. Layers and shapes are readable
/// during setup. The caller owns a detached options object which stays live
/// and exclusively available for the final write after the modal loop.
#[no_mangle]
pub unsafe extern "C" fn edit_import_layers(
    owner: *mut c_void,
    layers: *mut Json,
    shapes: *mut Json,
    options: *mut Json,
    mode: i32,
) -> bool {
    if !editor_available() || options.is_null() {
        return false;
    }
    let mode = match mode {
        CAD_MAP_NEW => CadMapping::New,
        CAD_MAP_PLACED => CadMapping::Placed,
        CAD_MAP_WALLS => CadMapping::Walls,
        _ => return false,
    };
    // SAFETY: no borrow of the host's inputs enters the form.
    let form = unsafe {
        CadLayers::read(PlanRef::from_raw(layers), PlanRef::from_raw(shapes))
            .form(mode, PlanRef::from_raw(options))
    };
    let Some(fields) = (unsafe { form.run(owner) }) else {
        return false;
    };
    fields.apply(unsafe { PlanEdit::from_raw(options) });
    true
}

fn import_fields(drawing: PlanRef<'_>, row: PlanRef<'_>, data: PlanRef<'_>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Drawing");
    fields.add(page, c"name", wide_str!("Name"), LABEL);
    let floor = fields.add(page, c"levelId", wide_str!("Floor"), CHOICE);
    if let Some(levels) = drawing.field(c"levels").duplicate() {
        floor.items(levels);
    }
    for (key, label) in [
        (c"x", wide_str!("Left").as_slice()),
        (c"y", wide_str!("Top").as_slice()),
    ] {
        fields
            .add(page, key, label, DISTANCE)
            .range(0., -100000000., 100000000.);
    }
    fields
        .add(page, c"rotation", wide_str!("Rotation"), DEGREES)
        .range(0., -36000., 36000.);
    fields
        .add(page, c"scale", wide_str!("Scale"), REAL_VALUE)
        .range(1., 0.0001, 10000.);
    fields.add(page, c"mono", wide_str!("Monochrome"), CHECK_BOX);
    fields
        .add(page, c"_layers", wide_str!("DXF layers"), ACTION_FIELD)
        .options(c"Layer Mapping...");
    fields.add(
        page,
        c"_walls",
        wide_str!("Convert to walls after OK"),
        CHECK_BOX,
    );

    let page = wide_str!("Source");
    let name = bounded_label(&[data.text(c"name")], 465);
    let units = bounded_label(&[data.text(c"units")], 32);
    let source = bounded_label(&[&name, c" (", &units, c")"], 511);
    let scale = row.num(c"scale");
    let length = |key: &CStr| plan_length_text(drawing, data.num(key) * scale);
    let size = CString::new(format!("{} x {}", length(c"w"), length(c"h"))).unwrap_or_default();
    let n = data.number(c"count", f64::from(data.field(c"shapes").count()));
    let layers = data.field(c"layers").count();
    let contents = CString::new(format!("{n:.0} entities on {layers} layers")).unwrap_or_default();
    fields
        .add(page, c"_source", page, READ_FIELD)
        .options(&source);
    fields
        .add(page, c"_size", wide_str!("Placed size"), READ_FIELD)
        .options(&size);
    fields
        .add(page, c"_count", wide_str!("Contents"), READ_FIELD)
        .options(&contents);
    fields
}

struct ImportEdit {
    row: DrawingRow,
    view: ViewMark,
    layers: CadLayers,
    initial: json::Owned,
    mapping: RefCell<Option<LayerForm>>,
    busy: Cell<bool>,
}

impl ImportEdit {
    fn capture(
        plan: PlanRef<'_>,
        identity: *mut Json,
    ) -> Option<(Rc<Self>, InspectorFields, json::Owned)> {
        let row = DrawingRow::capture(plan, c"cadImports", identity)?;
        let item = plan.field(c"cadImports").resolve_child(identity);
        let data = imported_source(plan, item);
        if !item.has(c"src") || data.is_null() {
            return None;
        }
        let layers = CadLayers::read(data.field(c"layers"), data.field(c"shapes"));
        let initial = layers.form(CadMapping::Placed, item).draft;
        let state = Rc::new(Self {
            row,
            view: ViewMark::capture(),
            layers,
            initial,
            mapping: RefCell::new(None),
            busy: Cell::new(false),
        });
        Some((state, import_fields(plan, item, data), item.duplicate()?))
    }

    fn locate(&self, plan: PlanRef<'_>) -> Option<i32> {
        if !self.view.current() {
            return None;
        }
        let i = self.row.locate(plan)?;
        let row = plan.field(c"cadImports").at(i);
        (!imported_source(plan, row).is_null()).then_some(i)
    }

    fn form(&self) -> Option<LayerForm> {
        let prior = self.mapping.try_borrow().ok()?;
        let options = prior
            .as_ref()
            .map_or_else(|| self.initial.view(), |form| form.draft.view());
        Some(self.layers.form(CadMapping::Placed, options))
    }
}

/// # Safety
/// Only the registered inspector may request a layer editor. Release all
/// inspector and drawing borrows before the nested modal loop.
unsafe extern "C" fn drawing_options(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<ImportEdit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    if state.busy.get()
        || ui.edit(|edit| edit.view().flag(c"_layers")) != Some(true)
        || state.locate(unsafe { PlanRef::from_raw(plan()) }).is_none()
    {
        return;
    }
    let _busy = TemporaryCell::new(&state.busy, true);
    let Some(form) = state.form() else { return };
    if let Some(accepted) = unsafe { form.run(h) } {
        if ui.active() && state.locate(unsafe { PlanRef::from_raw(plan()) }).is_some() {
            state.mapping.replace(Some(accepted));
        }
    }
}

/// Rotation is about the original drawing center. A simultaneous scale
/// change still uses the previous outline, as in the interactive tool.
fn position_import(
    plan: PlanRef<'_>,
    original: PlanRef<'_>,
    mut draft: PlanEdit<'_>,
) -> Option<i32> {
    draft.unset(c"_walls");
    if draft.view().text(c"name").is_empty() {
        draft.set_text(c"name", original.text(c"name"));
    }
    let angle = draft.view().num(c"rotation") - original.num(c"rotation");
    if angle.abs() > 1e-10 {
        if let Some(outline) = imported_outline(plan, original) {
            let arm = mul(sub(outline[2], outline[0]), 0.5);
            draft.set_xy(add(draft.view().xy(), sub(arm, rotate(arm, angle))));
        }
    }
    let levels = plan.field(c"levels");
    (0..levels.count())
        .rev()
        .find(|&i| draft.view().is(c"levelId", levels.at(i).id()))
}

/// # Safety
/// Run only on the editor thread. The row pointer is an identity and is
/// resolved against the current drawing before reading or writing the row.
#[no_mangle]
pub unsafe extern "C" fn import_specification(o: *mut Json) -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let Some((state, mut fields, mut draft)) =
        ImportEdit::capture(unsafe { PlanRef::from_raw(plan()) }, o)
    else {
        return false;
    };
    let Some(registration) = InspectorContext::register(state.clone()) else {
        return true;
    };
    let ui = Inspector {
        owner: app().main.get(),
        context: registration.token(),
        on_edit: Some(drawing_options),
        ..Default::default()
    };
    // SAFETY: every descriptor and the edit target have private ownership.
    // The registered callback cannot keep the inspector's edits alive.
    let accepted = unsafe { fields.edit_using(wide_str!("CAD Drawing"), &mut draft, ui) };
    std::mem::drop(registration);
    if !accepted {
        return true;
    }
    if let Some(mapping) = state.mapping.take() {
        mapping.apply(draft.edit());
    }
    let convert = draft.view().flag(c"_walls");
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = state.locate(drawing) else {
        return true;
    };
    let original = drawing.field(c"cadImports").at(index);
    let destination = position_import(drawing, original, draft.edit()).unwrap_or(app().level.get());
    let key = draft.view().id().to_owned();
    if draft.view().stamp(0) != original.stamp(0) {
        // SAFETY: the row has just been revalidated and no UI call or
        // remaining read-only borrow intervenes before this edit.
        let mut row = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"cadImports")
            .into_at(index);
        row.unset(c"layerMap");
        row.unset(c"hidden");
        row.merge(draft);
        unsafe { changed(true) };
    }
    if !mark.same_drawing() || !state.view.current() {
        return true;
    }
    let still_present = || {
        // SAFETY: read only the current plan, never the saved identity.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let row = drawing.field(c"cadImports").resolve_child(o);
        !row.is_null() && row.id() == key.as_c_str()
    };
    if destination != app().level.get() && still_present() {
        unsafe { change_floor(destination) };
        if !mark.on_floor(destination).same_drawing() || !still_present() {
            return true;
        }
        unsafe {
            select_one(o);
            update_ui();
        }
    }
    if convert
        && mark.on_floor(destination).same_drawing()
        && app().sel.get() == o
        && still_present()
    {
        unsafe { edit_command(CAD_WALLS) };
    }
    true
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

    fn tree(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }

    #[test]
    fn placement_reuses_only_identical_files_and_takes_ownership_once() {
        let mut plan = tree(r#"{"levels":[{"id":"L"}]}"#);
        let source = r#"{"id":"a","layers":[{}],"shapes":[{"x":1}]}"#;
        let data = tree(source);
        let original = data.view().as_ptr();
        let map = tree(r#"{"Walls":"walls"}"#);
        let mut edit = plan.edit();
        let row = place_group(&mut edit, data, c"L", v(1., 2.), map).unwrap();
        assert_eq!(row.view().text(c"name"), c"Drawing");
        assert_eq!(row.view().field(c"layerMap").text(c"Walls"), c"walls");
        let row = place_group(&mut edit, tree(source), c"L", v(2., 3.), tree("{}")).unwrap();
        assert!(!row.view().has(c"layerMap"));
        assert_eq!(edit.view().field(c"cadData").field(c"a").as_ptr(), original);
        let before = edit.view().stamp(0);
        for changed in [source.replace("1", "2"), source.replace("x", "y")] {
            assert!(place_group(&mut edit, tree(&changed), c"L", v(0., 0.), tree("{}")).is_none());
        }
        assert_eq!(edit.view().stamp(0), before);
    }

    #[test]
    fn malformed_or_full_import_collections_do_not_receive_orphaned_files() {
        let data = r#"{"id":"a","layers":[{}],"shapes":[{}]}"#;
        for items in [
            String::from("{}"),
            format!("[{}]", vec!["{}"; 1024].join(",")),
        ] {
            let mut plan = tree(&format!(
                r#"{{"levels":[{{"id":"L"}}],"cadImports":{items}}}"#
            ));
            assert!(
                place_group(&mut plan.edit(), tree(data), c"L", v(0., 0.), tree("{}")).is_none()
            );
            assert!(!plan.view().has(c"cadData"));
        }
    }

    #[test]
    fn outlines_mirrored_and_turned_drawings() {
        let mut p = tree(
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
        let mut p = tree(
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
    fn layer_form_owns_names_counts_and_only_its_editable_fields() {
        let table = {
            let rows = tree(r##"[{"name":"A","count":3,"color":"#ff0000"},{"name":"B"}]"##);
            let shapes = tree(r#"[{"l":0},{"l":1},{"l":1}]"#);
            CadLayers::read(rows.view(), shapes.view())
        };
        assert_eq!(table.rows[0].count, 3);
        assert_eq!(table.rows[0].color.as_c_str(), c"#ff0000");
        assert_eq!(table.rows[1].count, 2);
        assert_eq!(table.rows[1].name.as_c_str(), c"B");
        for mode in [CadMapping::Walls, CadMapping::Placed, CadMapping::New] {
            let mut options = tree(
                r#"{"scale":2,"layerMap":{"A":"walls"},"convert":{"A":"elevation"},"hidden":["B"]}"#,
            );
            let mut form = table.form(mode, options.view());
            form.draft.edit().unset(c"hidden");
            form.draft.edit().unset(c"layerMap");
            form.draft.edit().unset(c"convert");
            form.apply(options.edit());
            let saved = options.view();
            assert_eq!(saved.num(c"scale"), 2.);
            assert!(!saved.has(c"hidden"));
            assert_eq!(saved.has(c"layerMap"), mode == CadMapping::Walls);
            assert_eq!(saved.has(c"convert"), mode != CadMapping::New);
            for width in [0, 328, 719, 1234, i32::MAX] {
                let sizes = mode.widths(width);
                assert_eq!(sizes.iter().sum::<i32>(), (width - 4).max(320));
                assert_eq!(sizes[3] == 0, mode == CadMapping::Walls);
                assert_eq!(sizes[4] != 0, mode == CadMapping::New);
            }
        }
    }

    #[test]
    fn layer_limit_is_checked_before_allocating_form_rows() {
        let mut rows = json::Owned::empty_array();
        for _ in 0..IMPORT_LAYER_LIMIT {
            rows.edit().append_object();
        }
        let exact = CadLayers::read(rows.view(), PlanRef::empty());
        assert_eq!(exact.rows.len(), IMPORT_LAYER_LIMIT as usize);
        rows.edit().append_object();
        let over = CadLayers::read(rows.view(), PlanRef::empty());
        assert!(over.too_many && over.rows.is_empty());
    }

    #[test]
    fn maps_layers_by_name() {
        let built = tree(
            r#"[{"id":"walls","name":"walls"},{"id":"cad-import","name":"x"},
                {"id":"walls-ghost","name":"y"},{"id":"doors","name":"Doors"}]"#,
        );
        let custom = tree(r#"[{"id":"u1","name":"Deck"}]"#);
        let extra = tree(r#"[{"id":"cad:Beam","name":"Beam"}]"#);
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

        let mut o = tree("{}");
        map_layer(&mut o.edit(), c"A", c"walls");
        map_layer(&mut o.edit(), c"A", c"cad:A");
        assert_eq!(mapped_layer(o.view(), c"A"), c"cad:A");
        assert_eq!(mapped_layer(o.view(), c"B"), c"cad-import");
        map_layer(&mut o.edit(), c"A", c"cad-import");
        assert!(o.view().field(c"layerMap").is_null());
    }

    #[test]
    fn lists_created_layers_once() {
        let p = tree(
            r#"{"cadImports":[{"layerMap":{"1":"cad:B","2":"cad:","3":"walls","4":7}},{},
                {"layerMap":{"1":"cad:A","2":"cad:B"}}]}"#,
        );
        assert_eq!(created_layers(p.view()), [c"cad:B", c"cad:A"]);
        let hidden = tree(r#"{"hidden":["Walls","Notes"]}"#);
        assert!(layer_hidden(hidden.view(), c"Notes"));
        assert!(!layer_hidden(hidden.view(), c"notes"));
        let shapes = tree(r#"[{"l":0},{"l":1},{"l":1},{"l":2},{"l":-1},{}]"#);
        assert_eq!(layer_counts(shapes.view(), 2), [2, 2]);
    }

    #[test]
    fn imported_paths_keep_only_complete_pairs_and_stop_at_the_visitor() {
        let plan = tree(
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
        let p = tree(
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
