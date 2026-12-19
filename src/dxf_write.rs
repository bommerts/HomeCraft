use crate::*;
use std::ffi::{CStr, CString};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, IntoRawHandle};

/// Keep temporary geometry private and delete it when its last owner closes
/// the file. Neither an interrupted export nor an early return leaves a copy.
pub(crate) fn scratch_file() -> Option<File> {
    let mut id = _GUID::default();
    // SAFETY: CoCreateGuid writes one initialized GUID and retains no pointer.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return None;
    }
    let tail = u64::from_be_bytes(id.Data4);
    let name = format!(
        "OpenArchitect-{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}.tmp",
        id.Data1,
        id.Data2,
        id.Data3,
        tail >> 48,
        tail & 0xffffffffffff
    );
    const TEMPORARY: u32 = 0x100;
    const DELETE_ON_CLOSE: u32 = 0x04000000;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .attributes(TEMPORARY)
        .custom_flags(DELETE_ON_CLOSE)
        .open(std::env::temp_dir().join(name))
        .ok()
}

/// Transfer a new scratch file to a native caller. The caller closes a
/// successful result exactly once with fclose.
#[no_mangle]
pub extern "C" fn scratch_stream() -> *mut c_void {
    let Some(file) = scratch_file() else {
        return null_mut();
    };
    // SAFETY: the new read/write handle is exclusively owned here. The
    // descriptor takes ownership only on success.
    let fd = unsafe { _open_osfhandle(file.as_raw_handle() as isize, 2 | 32768 | 128) };
    if fd < 0 {
        return null_mut();
    }
    let _ = file.into_raw_handle();
    // SAFETY: the descriptor is live and has the matching binary mode.
    let stream = unsafe { _fdopen(fd, c"w+b".as_ptr().cast_mut()) };
    if stream.is_null() {
        // SAFETY: conversion failed, so the descriptor still owns the file.
        unsafe {
            _close(fd);
        }
    }
    stream
}

/// Buffer only one part of the export. Check the byte budget before each
/// write, including labels and large paths that occupy a single entity.
struct Entities {
    stream: BufWriter<File>,
    length: usize,
    failed: bool,
}

impl Entities {
    fn new() -> Option<Self> {
        Some(Self {
            stream: BufWriter::with_capacity(32768, scratch_file()?),
            length: 0,
            failed: false,
        })
    }
    fn bytes(&mut self, data: &[u8]) {
        if self.failed {
            return;
        }
        if data.len() > MAX_BYTES as usize - self.length || self.stream.write_all(data).is_err() {
            self.failed = true;
        } else {
            self.length += data.len();
        }
    }
    fn print(&mut self, args: std::fmt::Arguments<'_>) {
        if !self.failed && std::fmt::write(self, args).is_err() {
            self.failed = true;
        }
    }
    fn copy_to(&mut self, out: &NativeOutput) -> bool {
        if self.failed || self.stream.flush().is_err() || self.stream.rewind().is_err() {
            return false;
        }
        let mut data = [0u8; 32768];
        let mut remaining = self.length;
        while remaining > 0 {
            let n = remaining.min(data.len());
            if self.stream.get_mut().read_exact(&mut data[..n]).is_err() {
                return false;
            }
            out.bytes(&data[..n]);
            if !out.ok() {
                return false;
            }
            remaining -= n;
        }
        true
    }
}
impl std::fmt::Write for Entities {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.bytes(s.as_bytes());
        if self.failed {
            Err(std::fmt::Error)
        } else {
            Ok(())
        }
    }
}

const MAX_OUTPUT_LAYERS: i32 = 8192;
const FIRST_LAYER: i32 = 256;
const FIRST_HANDLE: i32 = 65536;
const MAX_ENTITIES: i32 = 2000000;
const MAX_BYTES: i64 = 512 * 1024 * 1024;
struct OutLayer {
    name: CString,
    counts: [i32; 256],
    aci: i32,
}

/// Layer order determines the entity handles. Keep first-use order even when
/// the drawing references the same layer with different capitalization.
#[derive(Default)]
struct Layers {
    rows: Vec<OutLayer>,
    index: std::collections::HashMap<Vec<u8>, usize>,
    current: Option<usize>,
    name: CString,
}

impl Layers {
    fn select(&mut self, name: CString) {
        self.name = name;
        self.current = None;
    }

    fn active(&mut self) -> Option<&mut OutLayer> {
        let index = match self.current {
            Some(i) => i,
            None => {
                let key = self.name.as_bytes().to_ascii_uppercase();
                let i = if let Some(&i) = self.index.get(&key) {
                    i
                } else {
                    if self.rows.len() >= MAX_OUTPUT_LAYERS as usize {
                        return None;
                    }
                    let i = self.rows.len();
                    self.rows.push(OutLayer {
                        name: self.name.clone(),
                        counts: [0; 256],
                        aci: 7,
                    });
                    self.index.insert(key, i);
                    i
                };
                self.current = Some(i);
                i
            }
        };
        self.rows.get_mut(index)
    }

    fn record(&mut self, aci: i32) -> bool {
        let Some(row) = self.active() else {
            return false;
        };
        let Some(count) = row.counts.get_mut(aci as usize) else {
            return false;
        };
        *count += 1;
        if row.counts[aci as usize] > row.counts[row.aci as usize] {
            row.aci = aci;
        }
        true
    }
}

/// The C interface sees this as an opaque pointer. Only the writer owns its
/// scratch stream. Closing it also deletes the temporary file.
pub struct DxfWriter {
    file: Entities,
    unit_code: i32,
    box_: Bounds,
    zmin: f64,
    zmax: f64,
    zoom: f64,
    scale: f64,
    count: i32,
    layers: Layers,
    prefix: String,
    modern: bool,
    rgb: bool,
    fills: bool,
    patterns: bool,
    centerlines: bool,
    failed: bool,
}

impl DxfWriter {
    pub(crate) fn new(options: PlanRef<'_>) -> Option<Box<Self>> {
        let unit = drawing_unit(options.text(c"units"));
        let rgb = !options.option(c"aci", true);
        let file = Entities::new()?;
        let mut writer = Box::new(Self {
            file,
            unit_code: unit.code,
            box_: Bounds::default(),
            zmin: 0.0,
            zmax: 0.0,
            zoom: clamp(options.number(c"zoom", 2.0), 0.01, 256.0),
            scale: unit.scale.recip(),
            count: 0,
            layers: Layers::default(),
            prefix: String::new(),
            modern: rgb || options.is(c"version", c"AC1018"),
            rgb,
            fills: options.option(c"fills", true),
            patterns: options.option(c"patterns", true),
            centerlines: options.flag(c"centerlines"),
            failed: false,
        });
        writer.select_layer(c"0");
        writer.layers.active()?;
        Some(writer)
    }

    /// Source names and centerline exports keep their original spelling.
    /// Resolve user and built-in layers while both trees are still borrowed.
    pub(crate) fn plan_layer(&mut self, library: PlanRef<'_>, drawing: PlanRef<'_>, name: &CStr) {
        if self.failed {
            return;
        }
        let name = if name.is_empty() { c"0" } else { name };
        let label = if self.centerlines {
            name
        } else if let Some(name) = after_prefix(name, b"cad:") {
            name
        } else {
            layer_label(library, drawing, name)
        };
        self.select_layer(label)
    }

    pub(crate) fn select_layer(&mut self, name: &CStr) {
        if !self.failed {
            self.layers.select(ascii_layer(&self.prefix, name));
        }
    }
}

fn to_rgb(c: u32) -> u32 {
    return (((((((c as u64) & 255u64) as u8) as u32) << 16)
        | ((((((((c as u16) as i32) >> 8) as u64) & 255u64) as u8) as u32) << 8))
        | (((((c >> 16) as u64) & 255u64) as u8) as u32));
}

fn from_rgb(c: u32) -> u32 {
    return ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8)) as u32)
        | (((c as u8) as u32) << 16));
}

/// Match the native byte limits. Drop incomplete UTF-8 sequences at a cut.
fn limited_name(value: &CStr, limit: usize) -> String {
    let bytes = value.to_bytes();
    bytes[..limit.min(bytes.len())]
        .utf8_chunks()
        .map(|part| part.valid())
        .collect()
}

fn ascii_layer(prefix: &str, name: &CStr) -> CString {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    let mut space = false;
    let name = limited_name(name, 900);
    for ch in prefix.chars().chain(name.chars()) {
        if out.len() >= 250 {
            break;
        }
        if ch <= ' ' {
            space = !out.is_empty();
            continue;
        }
        if space && out.len() < 249 {
            out.push(' ');
        }
        space = false;
        if ch >= '\x7f' {
            if out.len() + 7 * ch.len_utf16() > 250 {
                break;
            }
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(&mut out, "\\U+{unit:04X}").unwrap();
            }
        } else if "<>/\\\":;?*|=,\x60".contains(ch) {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        out.push('0');
    }
    // All control characters, including NUL, have been removed.
    CString::new(out).expect("ASCII layer name")
}

fn after_prefix<'a>(name: &'a CStr, prefix: &[u8]) -> Option<&'a CStr> {
    CStr::from_bytes_with_nul(name.to_bytes_with_nul().strip_prefix(prefix)?).ok()
}

fn layer_label<'a>(library: PlanRef<'a>, plan: PlanRef<'a>, key: &'a CStr) -> &'a CStr {
    let mut layer = library.field(c"layers").find_id(key);
    if layer.is_null() {
        let id = after_prefix(key, b"user:").unwrap_or(key);
        layer = plan.field(c"userLayers").find_id(id);
    }
    let name = layer.text(c"name");
    if name.is_empty() {
        key
    } else {
        name
    }
}

/// # Safety
/// The writer must be null or a live, exclusive export. The name must be
/// null or terminated. Resolving a plan layer requires a live scene.
#[no_mangle]
pub unsafe extern "C" fn dxf_layer(w: *mut DxfWriter, name: *const i8, source: bool) {
    // SAFETY: the caller exclusively borrows the writer for this operation.
    let Some(writer) = (unsafe { w.as_mut() }) else {
        return;
    };
    if writer.failed {
        return;
    }
    // SAFETY: native input text stays live until the name is copied.
    let name = if name.is_null() {
        c"0"
    } else {
        unsafe { CStr::from_ptr(name) }
    };
    let name = if name.is_empty() { c"0" } else { name };
    if source || writer.centerlines {
        writer.select_layer(name);
    } else if let Some(raw) = after_prefix(name, b"cad:") {
        writer.select_layer(raw);
    } else {
        // SAFETY: both lookups are synchronous reads of this scene only.
        let (library, drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        writer.plan_layer(library, drawing, name);
    }
}

/// # Safety
/// The options must be null or a live read-only tree for the call. Transfer
/// each non-null result once to dxf_finish, including on cancellation.
#[no_mangle]
pub unsafe extern "C" fn dxf_begin(options: *mut Json) -> *mut DxfWriter {
    // SAFETY: new copies every option it needs before returning.
    DxfWriter::new(unsafe { PlanRef::from_raw(options) }).map_or(null_mut(), Box::into_raw)
}

/// # Safety
/// The writer is null or readable and exclusively owned by the caller.
#[no_mangle]
pub unsafe extern "C" fn dxf_ready(w: *mut DxfWriter) -> bool {
    unsafe { w.as_ref() }.is_some_and(DxfWriter::ready)
}

/// # Safety
/// The writer is null or readable for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn dxf_centerlines(w: *mut DxfWriter) -> bool {
    unsafe { w.as_ref() }.is_some_and(DxfWriter::centerlines)
}

fn weight_code(px: f64) -> i32 {
    let mut best = 0;
    for value in [
        5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
        211,
    ] {
        if (px * 25. - f64::from(value)).abs() < (px * 25. - f64::from(best)).abs() {
            best = value;
        }
    }
    best
}

fn coord(value: f64) -> String {
    significant_text(value, 13)
}
fn degrees_of(rad: f64) -> f64 {
    let a = fmod(rad * 180. / std::f64::consts::PI, 360.);
    if a < 0. {
        a + 360.
    } else {
        a
    }
}

impl DxfWriter {
    pub(crate) fn ready(&self) -> bool {
        !self.failed && !self.file.failed
    }
    pub(crate) fn centerlines(&self) -> bool {
        self.centerlines
    }
    fn begin(&mut self, kind: &str, color: u32, width: f64, dash: i32, fill: bool) -> bool {
        if !self.ready() {
            return false;
        }
        let aci = cad_nearest(color, fill);
        if self.count >= MAX_ENTITIES || !self.layers.record(aci) {
            self.failed = true;
            return false;
        }
        let handle = FIRST_HANDLE + self.count;
        self.count += 1;
        let name = self.layers.name.to_string_lossy();
        let f = &mut self.file;
        f.print(format_args!(
            "0\n{kind}\n5\n{handle:X}\n330\n20\n100\nAcDbEntity\n8\n{name}\n62\n{aci}\n"
        ));
        if self.rgb && aci != 7 {
            f.print(format_args!("420\n{}\n", color & 0xffffff));
        }
        if width >= 0. {
            f.print(format_args!("370\n{}\n", weight_code(width)));
        }
        match dash {
            1 => f.bytes(b"6\nDASHED\n"),
            2 => f.bytes(b"6\nDOT\n"),
            3 => f.bytes(b"6\nCENTER\n"),
            4 => f.bytes(b"6\nHIDDEN\n"),
            _ => {}
        }
        self.ready()
    }
    fn track(&mut self, p: V) {
        if !(p.x + p.y).is_finite() || p.x.abs() > 1e12 || p.y.abs() > 1e12 {
            self.failed = true;
        } else {
            grow(&mut self.box_, p);
        }
    }
    fn xy(&self, p: V) -> V {
        v(self.scale * p.x, -self.scale * p.y)
    }
    fn write_xy(&mut self, index: i32, p: V, z: bool) {
        if !self.ready() {
            return;
        }
        let p = self.xy(p);
        self.track(p);
        self.file.print(format_args!(
            "{}\n{}\n{}\n{}\n",
            10 + index,
            coord(p.x),
            20 + index,
            coord(p.y)
        ));
        if z {
            self.file.print(format_args!("{}\n0\n", 30 + index));
        }
    }
    fn hatch(
        &mut self,
        points: &[V],
        ink: u32,
        angle: f64,
        spacing: f64,
        crossed: bool,
        circle: bool,
    ) {
        let Ok(n) = i32::try_from(points.len()) else {
            return;
        };
        let patterned = spacing > 0.;
        let enabled = if patterned { self.patterns } else { self.fills };
        if n < 2 || !enabled || !self.begin("HATCH", to_rgb(ink), -1., 0, !patterned) {
            return;
        }
        let name = if patterned { "_USER" } else { "SOLID" };
        let solid = i32::from(!patterned);
        self.file.print(format_args!("100\nAcDbHatch\n10\n0\n20\n0\n30\n0\n210\n0\n220\n0\n230\n1\n2\n{name}\n70\n{solid}\n71\n0\n91\n1\n92\n3\n72\n{}\n73\n1\n93\n{n}\n",i32::from(circle)));
        let mut sum = V::default();
        for &p in points {
            self.write_xy(0, p, false);
            if !self.ready() {
                return;
            }
            if circle {
                self.file.bytes(b"42\n1\n");
            }
            sum = add(sum, p);
        }
        self.file.print(format_args!("97\n0\n75\n1\n76\n{solid}\n"));
        if patterned {
            let spacing = spacing * self.scale;
            let lines = i32::from(crossed) + 1;
            self.file.print(format_args!(
                "52\n{}\n41\n{}\n77\n{}\n78\n{lines}\n",
                significant_text(degrees_of(-angle), 12),
                significant_text(spacing, 12),
                i32::from(crossed)
            ));
            for i in 0..lines {
                let a = -angle + f64::from(i) * std::f64::consts::PI / 2.;
                self.file.print(format_args!(
                    "53\n{}\n43\n0\n44\n0\n45\n{}\n46\n{}\n79\n0\n",
                    significant_text(degrees_of(a), 12),
                    significant_text(-sin(a) * spacing, 12),
                    significant_text(cos(a) * spacing, 12)
                ));
            }
        }
        self.file.bytes(b"98\n1\n");
        self.write_xy(0, mul(sum, 1. / f64::from(n)), false);
    }

    pub(crate) fn pattern(
        &mut self,
        points: &[V],
        ink: u32,
        angle: f64,
        spacing: f64,
        crossed: bool,
    ) {
        if spacing > 0. && points.len() >= 3 {
            self.hatch(points, ink, angle, spacing, crossed, false);
        }
    }
    pub(crate) fn path(
        &mut self,
        points: &[V],
        closed: bool,
        stroke: u32,
        fill: u32,
        width: f64,
        dash: i32,
    ) {
        let Ok(n) = i32::try_from(points.len()) else {
            return;
        };
        if !self.ready() || n < 2 {
            return;
        }
        if closed && n >= 3 && fill != u32::MAX {
            self.hatch(points, fill, 0., 0., false, false);
        }
        if stroke == u32::MAX && fill == u32::MAX {
            return;
        }
        let line = n == 2 && !closed;
        let outline = stroke == u32::MAX;
        let color = to_rgb(if outline { fill } else { stroke });
        if !self.begin(
            if line { "LINE" } else { "LWPOLYLINE" },
            color,
            if outline { 0.5 } else { width },
            dash,
            outline,
        ) {
            return;
        }
        if line {
            self.file.bytes(b"100\nAcDbLine\n");
            self.write_xy(0, points[0], true);
            self.write_xy(1, points[1], true);
        } else {
            self.file.print(format_args!(
                "100\nAcDbPolyline\n90\n{n}\n70\n{}\n43\n0\n",
                i32::from(closed)
            ));
            for &p in points {
                self.write_xy(0, p, false);
                if !self.ready() {
                    break;
                }
            }
        }
    }
    pub(crate) fn circle(
        &mut self,
        c: V,
        radius: f64,
        angle: f64,
        sweep: f64,
        ink: u32,
        fill: u32,
        width: f64,
        dash: i32,
    ) {
        use std::f64::consts::TAU;
        if !(radius + angle + sweep).is_finite() || radius <= 0. || !self.ready() {
            return;
        }
        let full = sweep.abs() >= TAU - 1e-6;
        if full && fill != u32::MAX {
            let q = [sub(c, v(radius, 0.)), add(c, v(radius, 0.))];
            self.hatch(&q, fill, 0., 0., false, true);
        }
        let outline = ink == u32::MAX;
        if outline && fill == u32::MAX {
            return;
        }
        let color = to_rgb(if outline { fill } else { ink });
        if !self.begin(
            if full { "CIRCLE" } else { "ARC" },
            color,
            if outline { 0.5 } else { width },
            if outline { 0 } else { dash },
            outline,
        ) {
            return;
        }
        self.file.bytes(b"100\nAcDbCircle\n");
        self.write_xy(0, c, true);
        let radius = radius * self.scale;
        self.file.print(format_args!("40\n{}\n", coord(radius)));
        let start = if sweep > 0. { -angle - sweep } else { -angle };
        if !full {
            self.file.print(format_args!(
                "100\nAcDbArc\n50\n{}\n51\n{}\n",
                coord(degrees_of(start)),
                coord(degrees_of(start + sweep.abs()))
            ));
        }
        let anchor = self.xy(c);
        crate::dxf::arc_bounds(
            &mut self.box_,
            anchor,
            radius,
            start,
            if full { TAU } else { sweep.abs() },
        );
    }
    fn spot(&mut self, pos: V, ink: u32) {
        if self.begin("POINT", to_rgb(ink), -1., 0, false) {
            self.file.bytes(b"100\nAcDbPoint\n");
            self.write_xy(0, pos, true);
        }
    }
}

/// # Safety
/// The writer is null or exclusively borrowed for the call.
#[no_mangle]
pub unsafe extern "C" fn dxf_circle(
    w: *mut DxfWriter,
    c: V,
    radius: f64,
    angle: f64,
    sweep: f64,
    ink: u32,
    fill: u32,
    width: f64,
    dash: i32,
) {
    if let Some(writer) = unsafe { w.as_mut() } {
        writer.circle(c, radius, angle, sweep, ink, fill, width, dash);
    }
}

/// # Safety
/// The input is null or contains n initialized, read-only points for the call.
unsafe fn native_points<'a>(p: *const V, n: i32) -> &'a [V] {
    if n <= 0
        || p.is_null()
        || !p.is_aligned()
        || n as usize > (isize::MAX as usize / size_of::<V>())
    {
        return &[];
    }
    // SAFETY: the host keeps all n points live until export returns.
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

/// # Safety
/// The writer is null or a live export. The caller supplies n readable points.
#[no_mangle]
pub unsafe extern "C" fn dxf_pattern(
    w: *mut DxfWriter,
    p: *const V,
    n: i32,
    ink: u32,
    angle: f64,
    spacing: f64,
    crossed: bool,
) {
    if let Some(writer) = unsafe { w.as_mut() } {
        // SAFETY: the points are borrowed only while the writer consumes them.
        writer.pattern(unsafe { native_points(p, n) }, ink, angle, spacing, crossed);
    }
}

/// # Safety
/// The writer is null or a live export. The caller supplies n readable points.
#[no_mangle]
pub unsafe extern "C" fn dxf_path(
    w: *mut DxfWriter,
    p: *const V,
    n: i32,
    closed: bool,
    stroke: u32,
    fill: u32,
    width: f64,
    dash: i32,
) {
    if let Some(writer) = unsafe { w.as_mut() } {
        // SAFETY: the points are borrowed only while the writer consumes them.
        writer.path(
            unsafe { native_points(p, n) },
            closed,
            stroke,
            fill,
            width,
            dash,
        );
    }
}

pub(crate) fn cad_stroke(style: &CStr) -> i32 {
    match style.to_bytes() {
        b"dashed" => 1,
        b"dot" => 2,
        b"center" => 3,
        b"hidden" => 4,
        _ => 0,
    }
}

fn stroke_code(style: &CStr) -> i32 {
    if style == c"dotted" {
        2
    } else {
        cad_stroke(style)
    }
}

/// # Safety
/// Lend a live exclusive writer and a separate readable CAD object. A
/// missing writer or shape cannot produce an exact DXF entity.
#[no_mangle]
pub unsafe extern "C" fn dxf_shape(w: *mut DxfWriter, o: *mut Json) -> bool {
    let Some(writer) = (unsafe { w.as_mut() }) else {
        return false;
    };
    writer.shape(unsafe { PlanRef::from_raw(o) })
}

impl DxfWriter {
    pub(crate) fn shape(&mut self, shape: PlanRef<'_>) -> bool {
        let pts = shape.field(c"pts");
        if pts.count() == 0 || shape.flag(c"oval") {
            return false;
        }
        let c = pts.at(0).xy();
        let color = |key: &CStr, fallback| {
            from_rgb(parse_color(shape.text(key).to_bytes(), true).unwrap_or(fallback))
        };
        let ink = color(c"color", 2828838);
        let fill = if shape.text(c"fill").is_empty() {
            u32::MAX
        } else {
            color(c"fill", 0xffffff)
        };
        let dash = stroke_code(shape.text(c"dash"));
        let width = shape.number(c"weight", 1.);
        match shape.text(c"kind").to_bytes() {
            b"point" => self.spot(c, ink),
            b"circle" => self.circle(
                c,
                shape.num(c"r"),
                0.,
                std::f64::consts::TAU,
                ink,
                fill,
                width,
                dash,
            ),
            b"arc" if pts.count() == 3 => {
                let Some((center, sweep)) = arc_through(c, pts.at(1).xy(), pts.at(2).xy()) else {
                    return false;
                };
                self.circle(
                    center,
                    dist(c, center),
                    atan2(c.y - center.y, c.x - center.x),
                    sweep,
                    ink,
                    fill,
                    width,
                    dash,
                );
            }
            b"ellipse" => {
                let rx = shape.num(c"rx");
                let ry = shape.num(c"ry");
                let angle = shape.num(c"rot");
                if rx <= 0. || ry <= 0. {
                    return true;
                }
                let major = rotate(
                    v(fmax(rx, ry), 0.),
                    angle
                        + if ry > rx {
                            std::f64::consts::FRAC_PI_2
                        } else {
                            0.
                        },
                );
                if fill != u32::MAX && self.fills {
                    self.hatch(&cad_polyline(shape, 128).points, fill, 0., 0., false, false);
                }
                if !self.begin("ELLIPSE", to_rgb(ink), width, dash, false) {
                    return true;
                }
                self.file.bytes(b"100\nAcDbEllipse\n");
                self.write_xy(0, c, true);
                let axis = self.xy(major);
                let a = rotate(v(rx, 0.), angle);
                let b = rotate(v(0., ry), angle);
                let span = v(hypot(a.x, b.x), hypot(a.y, b.y));
                self.track(self.xy(sub(c, span)));
                self.track(self.xy(add(c, span)));
                self.file.print(format_args!(
                    "11\n{}\n21\n{}\n31\n0\n40\n{}\n41\n0\n42\n6.283185307179586\n",
                    coord(axis.x),
                    coord(axis.y),
                    coord(fmin(rx, ry) / fmax(rx, ry))
                ));
            }
            _ => return false,
        }
        true
    }
}

/// DXF versions before 2007 store non-ASCII characters as one escape per
/// UTF-16 word. A supplementary character therefore needs two escapes.
fn escaped_label(text: &CStr) -> Option<(CString, bool)> {
    use std::fmt::Write;
    let text = text.to_str().ok()?;
    let mut length = 0;
    let mut multi = false;
    let mut units = 0;
    for c in text.encode_utf16() {
        units += 1;
        if units >= 262144 {
            return None;
        }
        multi |= c == 10 || c == 13;
        length += if c >= 127 || c == 37 { 7 } else { 1 };
    }
    if units == 0 {
        return None;
    }
    multi |= length > 249;
    let mut out = String::with_capacity(length);
    let mut chars = text.encode_utf16().peekable();
    while let Some(c) = chars.next() {
        match c {
            10 | 13 => {
                if c == 13 && chars.peek() == Some(&10) {
                    chars.next();
                }
                out.push_str("\\P");
            }
            9 => out.push(' '),
            0..=31 => {}
            _ if c >= 127 || c == 37 || (c == 92 && chars.peek() == Some(&85)) => {
                write!(&mut out, "\\U+{c:04X}").ok()?;
            }
            _ => {
                if multi && matches!(c, 92 | 123 | 125) {
                    out.push('\\');
                }
                out.push(c as u8 as char);
            }
        }
    }
    Some((CString::new(out).ok()?, multi))
}

/// Group 3 is limited to 250 ASCII bytes. Keep a seven-byte escape intact.
fn label_chunk(bytes: &[u8]) -> usize {
    if bytes.len() <= 250 {
        return bytes.len();
    }
    (244..250)
        .find(|&i| bytes[i..].starts_with(b"\\U+"))
        .unwrap_or(250)
}

/// # Safety
/// The writer must be null or a live export. Text must be null or terminated.
#[no_mangle]
pub unsafe extern "C" fn dxf_caption(
    w: *mut DxfWriter,
    p: V,
    s: *const i8,
    size: f64,
    angle: f64,
    ink: u32,
    align: u32,
    baseline: i32,
) {
    if s.is_null() {
        return;
    }
    if let Some(writer) = unsafe { w.as_mut() } {
        // SAFETY: the label is read only during the call.
        writer.caption(
            p,
            unsafe { CStr::from_ptr(s) },
            size,
            angle,
            ink,
            align,
            baseline,
        );
    }
}

impl DxfWriter {
    pub(crate) fn caption(
        &mut self,
        p: V,
        text: &CStr,
        size: f64,
        angle: f64,
        ink: u32,
        align: u32,
        baseline: i32,
    ) {
        if !self.ready()
            || text
                .to_bytes()
                .iter()
                .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            || size <= 0.
        {
            return;
        }
        let Some((encoded, multi)) = escaped_label(text) else {
            self.failed = true;
            return;
        };
        if !self.begin(
            if multi { "MTEXT" } else { "TEXT" },
            to_rgb(ink),
            -1.,
            0,
            false,
        ) {
            return;
        }
        let col = match align {
            6 => 1,
            2 => 2,
            _ => 0,
        };
        self.file.bytes(if multi {
            b"100\nAcDbMText\n"
        } else {
            b"100\nAcDbText\n"
        });
        self.write_xy(0, p, true);
        self.file
            .print(format_args!("40\n{}\n", coord(size * self.scale)));
        if multi {
            let row = match baseline {
                2 => 0,
                1 => 1,
                _ => 2,
            };
            self.file
                .print(format_args!("41\n0\n71\n{}\n72\n1\n", 1 + row * 3 + col));
            let mut rest = encoded.as_bytes();
            while rest.len() > 250 {
                let (chunk, tail) = rest.split_at(label_chunk(rest));
                self.file.bytes(b"3\n");
                self.file.bytes(chunk);
                self.file.bytes(b"\n");
                rest = tail;
            }
            self.file.bytes(b"1\n");
            self.file.bytes(rest);
            self.file.print(format_args!(
                "\n7\nStandard\n11\n{}\n21\n{}\n31\n0\n",
                coord(cos(angle)),
                coord(-sin(angle))
            ));
        } else {
            self.file.bytes(b"1\n");
            self.file.bytes(encoded.as_bytes());
            self.file.print(format_args!(
                "\n50\n{}\n7\nStandard\n72\n{col}\n",
                coord(degrees_of(-angle))
            ));
            self.write_xy(1, p, true);
            self.file.print(format_args!(
                "100\nAcDbText\n73\n{}\n",
                i64::from(baseline) + 1
            ));
        }
    }
    pub(crate) fn primitive(&mut self, shape: ImportedShape<'_>) -> bool {
        if !self.ready() {
            return false;
        }
        self.select_layer(if shape.layer.is_empty() {
            c"0"
        } else {
            shape.layer
        });
        let dash = stroke_code(shape.dash);
        let width = if shape.weight < 0. {
            0.75
        } else {
            shape.weight / 25.
        };
        let ink = from_rgb(if shape.owner.flag(c"mono") {
            cad_paper_color(shape.color, shape.fill, true)
        } else {
            shape.color
        });
        let (stroke, fill) = if shape.fill {
            (u32::MAX, ink)
        } else {
            (ink, u32::MAX)
        };
        match shape.geometry {
            ImportedGeometry::Path {
                points,
                hatch: Some((angle, spacing)),
            } => self.pattern(points, ink, angle, spacing, false),
            ImportedGeometry::Path {
                points,
                hatch: None,
            } => self.path(
                points,
                shape.closed || shape.fill,
                stroke,
                fill,
                width,
                if shape.fill { 0 } else { dash },
            ),
            ImportedGeometry::Curve {
                center,
                radius,
                angle,
                sweep,
                full,
            } => {
                self.circle(
                    center,
                    radius,
                    angle,
                    if full { std::f64::consts::TAU } else { sweep },
                    stroke,
                    fill,
                    width,
                    dash,
                );
            }
            ImportedGeometry::Point { center, .. } => self.spot(center, ink),
            ImportedGeometry::Label {
                anchor,
                angle,
                height,
            } => {
                let (align, base) = cad_alignment(shape.source);
                self.caption(
                    anchor,
                    shape.source.text(c"s"),
                    height,
                    angle,
                    ink,
                    align,
                    base,
                );
            }
        }
        self.ready()
    }

    /// Map scene coordinates (X, height, plan Y) to a four-corner 3DFACE.
    /// Repeat the last corner, as required for triangles.
    pub(crate) fn triangle(&mut self, vertices: &[V3; 3], color: u32) -> bool {
        if !self.begin("3DFACE", color, -1., 0, true) {
            return false;
        }
        self.file.bytes(b"100\nAcDbFace\n");
        for (i, p) in vertices.iter().chain(&vertices[2..]).enumerate() {
            let pos = self.xy(v(p.x, p.z));
            let z = p.y * self.scale;
            if !z.is_finite() {
                self.failed = true;
                return false;
            }
            self.track(pos);
            self.zmin = fmin(self.zmin, z);
            self.zmax = fmax(self.zmax, z);
            self.file.print(format_args!(
                "{}\n{}\n{}\n{}\n{}\n{}\n",
                10 + i,
                coord(pos.x),
                20 + i,
                coord(pos.y),
                30 + i,
                coord(z)
            ));
        }
        self.ready()
    }
}

/// # Safety
/// The writer must be a live export. The element and its non-null text,
/// trees and vertex array remain readable for the call.
#[no_mangle]
pub unsafe extern "C" fn dxf_primitive(w: *mut DxfWriter, e: *const ImportElement) -> bool {
    if w.is_null() || e.is_null() {
        return false;
    }
    // SAFETY: all borrowed fields are read synchronously and none are retained.
    unsafe {
        let e = &*e;
        let geometry = match e.kind {
            IMPORT_PATH => ImportedGeometry::Path {
                points: native_points(e.points, e.n),
                hatch: e.hatch.then_some((e.angle, e.spacing)),
            },
            IMPORT_POINT => ImportedGeometry::Point {
                center: e.anchor,
                radius: e.radius,
            },
            IMPORT_LABEL => ImportedGeometry::Label {
                anchor: e.anchor,
                angle: e.angle,
                height: e.height,
            },
            IMPORT_CIRCLE | IMPORT_ARC => ImportedGeometry::Curve {
                center: e.anchor,
                radius: e.radius,
                angle: e.angle,
                sweep: e.sweep,
                full: e.kind == IMPORT_CIRCLE,
            },
            _ => return (*w).ready(),
        };
        let shape = ImportedShape {
            geometry,
            color: e.color,
            weight: e.weight,
            closed: e.closed,
            fill: e.fill,
            source: PlanRef::from_raw(e.source),
            owner: PlanRef::from_raw(e.owner),
            layer: if e.layer.is_null() {
                c""
            } else {
                CStr::from_ptr(e.layer)
            },
            dash: if e.dash.is_null() {
                c""
            } else {
                CStr::from_ptr(e.dash)
            },
            mapped: c"",
        };
        (*w).primitive(shape)
    }
}

/* Input axes are the native 3D scene's X, height, plan Y, in inches. */

/// # Safety
/// The writer is a live export. The input points to three readable vertices.
#[no_mangle]
pub unsafe extern "C" fn dxf_face(w: *mut DxfWriter, q: *const V3, color0: u32) -> bool {
    if w.is_null() || q.is_null() {
        return false;
    }
    // SAFETY: the native face format supplies exactly three vertices.
    unsafe { (*w).triangle(&*q.cast::<[V3; 3]>(), color0) }
}

// Stable handles below 0x100 are reserved for built-in records. Geometry
// starts at 0x10000 so names and counts can be discovered while streaming.
fn table(out: &NativeOutput, name: &str, handle: i32, count: i32) {
    out.print(format_args!(
        "0\nTABLE\n2\n{name}\n5\n{handle:X}\n330\n0\n100\nAcDbSymbolTable\n70\n{count}\n"
    ));
}
fn record(out: &NativeOutput, kind: &str, handle: i32, owner: i32, subtype: &str) {
    out.print(format_args!("0\n{kind}\n5\n{handle:X}\n330\n{owner:X}\n100\nAcDbSymbolTableRecord\n100\nAcDb{subtype}TableRecord\n"));
}
fn line_type(out: &NativeOutput, handle: i32, name: &str, pattern: &[f64], scale: f64) {
    record(out, "LTYPE", handle, 3, "Linetype");
    let total = pattern.iter().fold(0., |sum, x| sum + x.abs());
    out.print(format_args!(
        "2\n{name}\n70\n0\n3\n{name}\n72\n65\n73\n{}\n40\n{}\n",
        pattern.len(),
        significant_text(total * scale, 10)
    ));
    for &part in pattern {
        out.print(format_args!(
            "49\n{}\n74\n0\n",
            significant_text(part * scale, 10)
        ));
    }
}
fn space_block(out: &NativeOutput, name: &str, paper_space: bool) {
    let h = 34 + i32::from(paper_space) * 2;
    let owner = 32 + i32::from(paper_space);
    let flag = if paper_space { "67\n1\n" } else { "" };
    out.print(format_args!("0\nBLOCK\n5\n{h:X}\n330\n{owner:X}\n100\nAcDbEntity\n{flag}8\n0\n100\nAcDbBlockBegin\n2\n{name}\n70\n0\n10\n0\n20\n0\n30\n0\n3\n{name}\n1\n\n0\nENDBLK\n5\n{:X}\n330\n{owner:X}\n100\nAcDbEntity\n{flag}8\n0\n100\nAcDbBlockEnd\n",h+1));
}

impl DxfWriter {
    fn header(&self, out: &NativeOutput) {
        let lo = self.box_.lo;
        let hi = self.box_.hi;
        let version = if self.modern { "AC1018" } else { "AC1015" };
        let metric = (4..=6).contains(&self.unit_code);
        out.print(format_args!("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\n{version}\n9\n$DWGCODEPAGE\n3\nANSI_1252\n9\n$INSBASE\n10\n0\n20\n0\n30\n0\n9\n$EXTMIN\n10\n{lx}\n20\n{ly}\n30\n{}\n9\n$EXTMAX\n10\n{hx}\n20\n{hy}\n30\n{}\n9\n$LIMMIN\n10\n{lx}\n20\n{ly}\n9\n$LIMMAX\n10\n{hx}\n20\n{hy}\n9\n$LTSCALE\n40\n1\n9\n$TEXTSTYLE\n7\nStandard\n9\n$CLAYER\n8\n0\n9\n$LUNITS\n70\n{}\n9\n$INSUNITS\n70\n{}\n9\n$MEASUREMENT\n70\n{}\n9\n$HANDSEED\n5\n{:X}\n0\nENDSEC\n0\nSECTION\n2\nCLASSES\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n",
            coord(self.zmin),coord(self.zmax),if metric{2}else{4},self.unit_code,i32::from(metric),FIRST_HANDLE+self.count,
            lx=coord(lo.x),ly=coord(lo.y),hx=coord(hi.x),hy=coord(hi.y)));
        const END: &[u8] = b"0\nENDTAB\n";
        table(out, "VPORT", 1, 1);
        record(out, "VPORT", 2, 1, "Viewport");
        let height = 1.1 * fmax(1., fmax(hi.y - lo.y, (hi.x - lo.x) / 1.6));
        out.print(format_args!("2\n*Active\n70\n0\n10\n0\n20\n0\n11\n1\n21\n1\n12\n{}\n22\n{}\n13\n0\n23\n0\n14\n1\n24\n1\n15\n1\n25\n1\n16\n0\n26\n0\n36\n1\n17\n0\n27\n0\n37\n0\n40\n{}\n41\n1.6\n42\n50\n43\n0\n44\n0\n50\n0\n51\n0\n71\n0\n72\n100\n73\n1\n74\n3\n75\n0\n76\n0\n77\n0\n78\n0\n",coord((lo.x+hi.x)*0.5),coord((lo.y+hi.y)*0.5),coord(height)));
        out.bytes(END);
        table(out, "LTYPE", 3, 7);
        let scale = 2. * self.scale / self.zoom;
        line_type(out, 4, "ByBlock", &[], scale);
        line_type(out, 5, "ByLayer", &[], scale);
        line_type(out, 6, "Continuous", &[], scale);
        line_type(out, 7, "DASHED", &[12., -6.], scale);
        line_type(out, 8, "HIDDEN", &[6., -3.], scale);
        line_type(out, 9, "DOT", &[0., -4.], scale);
        line_type(out, 10, "CENTER", &[16., -4., 3., -4.], scale);
        out.bytes(END);
        table(out, "LAYER", 11, self.layers.rows.len() as i32);
        for (i, layer) in self.layers.rows.iter().enumerate() {
            record(out, "LAYER", FIRST_LAYER + i as i32, 11, "Layer");
            out.print(format_args!(
                "2\n{}\n70\n0\n62\n{}\n6\nContinuous\n370\n-3\n",
                layer.name.to_string_lossy(),
                layer.aci
            ));
        }
        out.bytes(END);
        table(out, "STYLE", 12, 1);
        record(out, "STYLE", 13, 12, "TextStyle");
        out.bytes(b"2\nStandard\n70\n0\n40\n0\n41\n1\n50\n0\n71\n0\n42\n2.5\n3\narial.ttf\n4\n\n");
        out.bytes(END);
        table(out, "VIEW", 14, 0);
        out.bytes(END);
        table(out, "UCS", 15, 0);
        out.bytes(END);
        table(out, "APPID", 16, 1);
        record(out, "APPID", 17, 16, "RegApp");
        out.bytes(b"2\nACAD\n70\n0\n");
        out.bytes(END);
        table(out, "DIMSTYLE", 18, 1);
        out.bytes(b"100\nAcDbDimStyleTable\n71\n1\n340\n13\n0\nDIMSTYLE\n105\n13\n330\n12\n100\nAcDbSymbolTableRecord\n100\nAcDbDimStyleTableRecord\n2\nStandard\n70\n0\n");
        out.bytes(END);
        table(out, "BLOCK_RECORD", 31, 2);
        record(out, "BLOCK_RECORD", 32, 31, "Block");
        out.bytes(b"2\n*Model_Space\n");
        record(out, "BLOCK_RECORD", 33, 31, "Block");
        out.bytes(b"2\n*Paper_Space\n");
        out.bytes(END);
        out.bytes(b"0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n");
        space_block(out, "*Model_Space", false);
        space_block(out, "*Paper_Space", true);
        out.bytes(b"0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    }

    fn write_to(mut self: Box<Self>, out: &NativeOutput) -> bool {
        if !self.ready() || self.count == 0 {
            return false;
        }
        const END:&[u8]=b"0\nENDSEC\n0\nSECTION\n2\nOBJECTS\n0\nDICTIONARY\n5\n26\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nACAD_GROUP\n350\n27\n0\nDICTIONARY\n5\n27\n330\n26\n100\nAcDbDictionary\n281\n1\n0\nENDSEC\n0\nEOF\n";
        self.header(out);
        let Some(pos) = out.position() else {
            return false;
        };
        let bytes = MAX_BYTES - pos;
        if bytes < (self.file.length + END.len()) as i64 || !self.file.copy_to(out) {
            return false;
        }
        out.bytes(END);
        out.position().is_some_and(|n| n <= MAX_BYTES)
    }
    /// # Safety
    /// Lend a separate open binary output stream exclusively until return.
    pub(crate) unsafe fn finish(self: Box<Self>, out: *mut c_void) -> bool {
        (unsafe { NativeOutput::with(out, |sink| self.write_to(sink)) }) == Some(true)
    }
}

/// # Safety
/// The writer must be null or the unique result of dxf_begin. This consumes
/// it even if the output is null or writing fails. Output is a separate,
/// live writable CRT stream if present.
#[no_mangle]
pub unsafe extern "C" fn dxf_finish(w: *mut DxfWriter, out: *mut c_void) -> bool {
    if w.is_null() {
        return false;
    }
    // SAFETY: the host transfers the box back exactly once.
    unsafe { Box::from_raw(w).finish(out) }
}

/// # Safety
/// The UI thread owns the current drawing and the destination stream.
/// Options can be a subtree of the drawing, so snapshot them before
/// entering temporary floor views.
#[no_mangle]
pub unsafe extern "C" fn dxf_write(out: *mut c_void, options: *mut Json) -> bool {
    let options = unsafe { PlanRef::from_raw(options) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    unsafe { write_floors(out, options.view()) }
}

/// # Safety
/// The output must be writable, the drawing live on the UI thread and
/// options independent of the drawing during these temporary views.
unsafe fn write_floors(out: *mut c_void, options: PlanRef<'_>) -> bool {
    if out.is_null() {
        return false;
    }
    let Some(mut writer) = DxfWriter::new(options) else {
        return false;
    };
    let all = options.flag(c"all");
    let level = app().level.get();
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let floors: Vec<_> = levels
        .children()
        .enumerate()
        .filter_map(|(index, row)| {
            if !all && index as i32 != level {
                return None;
            }
            let prefix = if !all {
                String::new()
            } else if writer.centerlines() {
                format!("Floor_{}_", index + 1)
            } else {
                format!("{} - ", limited_name(row.text(c"name"), 480))
            };
            Some((index as i32, prefix))
        })
        .collect();
    for (index, prefix) in floors {
        writer.prefix = prefix;
        if all {
            writer.select_layer(c"0");
        }
        if !unsafe { draw_dxf_floor(&mut writer, index, options) } {
            return false;
        }
    }
    unsafe { writer.finish(out) }
}

/// # Safety
/// Export the active drawing on the editor thread using detached settings.
unsafe fn write_drawing(path: &DrawingPath, options: PlanRef<'_>) -> bool {
    let Some(out) = StagedFile::create(path) else {
        return false;
    };
    let written = unsafe { write_floors(out.stream(), options) };
    out.finish(written)
}

/// # Safety
/// Supply a terminated path and null or readable options on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn save_dxf(path: *mut u16, options: *mut Json) -> bool {
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let options = unsafe { PlanRef::from_raw(options) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    unsafe { write_drawing(&path, options.view()) }
}

#[derive(Clone)]
struct DrawingChoice {
    unit: CString,
    scale: CString,
    version: CString,
    dwg_version: CString,
    fills: bool,
    patterns: bool,
    aci: bool,
}
impl Default for DrawingChoice {
    fn default() -> Self {
        Self {
            unit: CString::default(),
            scale: c"48".to_owned(),
            version: c"AC1015".to_owned(),
            dwg_version: c"ACAD2018".to_owned(),
            fills: true,
            patterns: true,
            aci: true,
        }
    }
}
thread_local! {
    static DRAWING_CHOICE:std::cell::RefCell<DrawingChoice>=std::cell::RefCell::new(DrawingChoice::default());
}

impl DrawingChoice {
    fn options(&self, drawing: PlanRef<'_>, command: i32) -> json::Owned {
        let mut options = json::Owned::empty_object();
        let mut edit = options.edit();
        let dwg = matches!(command, DWG_FILE | DWG_ALL_FILE);
        let all = matches!(command, DXF_ALL_FILE | DWG_ALL_FILE);
        edit.set_text(c"format", if dwg { c"dwg" } else { c"dxf" });
        edit.set_text(c"scope", if all { c"all" } else { c"current" });
        edit.set_text(c"layerSetId", drawing.text(c"activeLayerSet"));
        let units = if !self.unit.is_empty() {
            self.unit.as_c_str()
        } else if plan_units(drawing) >= MM {
            c"mm"
        } else {
            c"in"
        };
        edit.set_text(c"units", units);
        edit.set_text(c"scale", &self.scale);
        edit.set_text(c"version", &self.version);
        edit.set_text(c"dwgVersion", &self.dwg_version);
        edit.set_flag(c"fills", self.fills);
        edit.set_flag(c"patterns", self.patterns);
        edit.set_flag(c"aci", self.aci);
        options
    }

    fn accepted(mut options: PlanEdit<'_>, indexed_version: CString) -> Self {
        let values = options.view();
        let choice = Self {
            unit: values.text(c"units").to_owned(),
            scale: values.text(c"scale").to_owned(),
            version: indexed_version,
            dwg_version: values.text(c"dwgVersion").to_owned(),
            fills: values.flag(c"fills"),
            patterns: values.flag(c"patterns"),
            aci: values.flag(c"aci"),
        };
        let all = values.is(c"scope", c"all");
        let modern = values.is(c"format", c"dwg") || !choice.aci;
        let scale = numeric_prefix(&choice.scale).map_or(0., |(value, _)| value);
        options.set_flag(c"all", all);
        options.set_number(c"zoom", 96. / fmax(1., scale));
        if modern {
            options.set_text(c"version", c"AC1018");
        }
        choice
    }
}

struct ExportFields {
    initial: json::Owned,
    indexed: std::cell::Cell<bool>,
    indexed_version: std::cell::RefCell<CString>,
}

impl ExportFields {
    fn revise(&self, changes: PlanRef<'_>) -> Option<json::Owned> {
        let mut draft = edited_draft(self.initial.view(), changes)?;
        let indexed = draft.view().flag(c"aci");
        if indexed {
            if self.indexed.get() && changes.has(c"version") {
                self.indexed_version
                    .replace(changes.text(c"version").to_owned());
            }
            draft
                .edit()
                .set_text(c"version", &self.indexed_version.borrow());
        } else {
            draft.edit().set_text(c"version", c"AC1018");
        }
        self.indexed.set(indexed);
        Some(draft)
    }
}

extern "C" fn drawing_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(fields) = InspectorContext::<ExportFields>::lookup(context) else {
        return;
    };
    let Some(update) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    let Some(draft) = update.edit(|edit| fields.revise(edit.view())).flatten() else {
        return;
    };
    let dwg = draft.view().is(c"format", c"dwg");
    let indexed = draft.view().flag(c"aci");
    update.sync(fields.initial.view(), draft.view(), c"version");
    update.enable(c"version", indexed && !dwg);
    update.enable(c"dwgVersion", dwg);
}

fn drawing_fields_for(drawing: PlanRef<'_>, available: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Drawing"), c"scope", wide_str!("Floors"), CHOICE)
        .options(c"current=Current floor|all=All floors (prefix layers with floor name)");
    fields
        .add(
            wide_str!("Drawing"),
            c"layerSetId",
            wide_str!("Layer set"),
            CHOICE,
        )
        .items(
            drawing
                .field(c"layerSets")
                .duplicate()
                .unwrap_or_else(json::Owned::empty_array),
        );
    fields
        .add(
            wide_str!("Drawing"),
            c"units",
            wide_str!("Drawing units"),
            CHOICE,
        )
        .options(c"in=Inches|ft=Feet|mm=Millimeters|cm=Centimeters|m=Meters");
    fields.add(wide_str!("Drawing"),c"scale",wide_str!("Text and symbol scale"),CHOICE).options(c"96=1/8\" to 1 foot (1:96)|64=3/16\" to 1 foot (1:64)|48=1/4\" to 1 foot (1:48)|24=1/2\" to 1 foot (1:24)|50=1:50|100=1:100|200=1:200");
    fields
        .add(
            wide_str!("Drawing"),
            c"fills",
            wide_str!("Export filled areas"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Drawing"),
            c"patterns",
            wide_str!("Export pattern lines"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Drawing"),
            c"aci",
            wide_str!("Use AutoCAD index colors"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Drawing"),
            c"_size",
            wide_str!("Dimensions"),
            READ_FIELD,
        )
        .options(c"All objects are exported at full size.");
    fields
        .add(
            wide_str!("File"),
            c"format",
            wide_str!("File format"),
            CHOICE,
        )
        .options(if available {
            c"dxf=DXF (ASCII)|dwg=DWG (ODA File Converter)"
        } else {
            c"dxf=DXF (ASCII)|dwg=DWG (requires ODA File Converter)"
        });
    fields
        .add(
            wide_str!("File"),
            c"version",
            wide_str!("DXF version"),
            CHOICE,
        )
        .options(c"AC1015=AutoCAD 2000|AC1018=AutoCAD 2004");
    fields.add(wide_str!("File"),c"dwgVersion",wide_str!("DWG version"),CHOICE).options(c"ACAD2018=AutoCAD 2018|ACAD2013=AutoCAD 2013|ACAD2010=AutoCAD 2010|ACAD2007=AutoCAD 2007|ACAD2004=AutoCAD 2004|ACAD2000=AutoCAD 2000");
    fields
        .add(
            wide_str!("File"),
            c"_rgb",
            wide_str!("RGB colors"),
            READ_FIELD,
        )
        .options(c"True color uses DXF 2004.");
    fields
}

/// # Safety
/// Supply the active editor on the UI thread. The inspector and save dialog
/// can dispatch further messages. Keep only private options across them.
#[no_mangle]
pub unsafe extern "C" fn export_drawing(command: i32) -> bool {
    use std::rc::Rc;
    let Some(source) = DrawingMark::capture() else {
        return false;
    };
    let mut converter = [0u16; 260];
    // SAFETY: the converter search writes at most MAX_PATH units.
    let available = unsafe { find_converter(converter.as_mut_ptr()) };
    if !source.current() {
        return true;
    }
    let choice = DRAWING_CHOICE.with_borrow(Clone::clone);
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let mut options = choice.options(drawing, command);
    let mut fields = drawing_fields_for(drawing, available);
    let Some(initial) = options.view().duplicate() else {
        return false;
    };
    let state = Rc::new(ExportFields {
        initial,
        indexed: std::cell::Cell::new(false),
        indexed_version: std::cell::RefCell::new(choice.version),
    });
    let Some(context) = InspectorContext::register(state.clone()) else {
        return false;
    };
    let ui = Inspector {
        owner: app().main.get(),
        context: context.token(),
        on_edit: Some(drawing_fields),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Export Drawing"), &mut options, ui) }
        || !source.current()
    {
        return true;
    }
    std::mem::drop(context);
    let choice = DrawingChoice::accepted(options.edit(), state.indexed_version.borrow().clone());
    DRAWING_CHOICE.replace(choice);
    let dwg = options.view().is(c"format", c"dwg");
    if dwg && !available {
        unsafe {
            notice(wide_ptr!("DWG requires ODA File Converter. Install it in Program Files or export a DXF drawing."));
        }
        return true;
    }
    let (ext, filter) = if dwg {
        ("dwg", "AutoCAD drawing (*.dwg)\0*.dwg\0")
    } else {
        ("dxf", "AutoCAD DXF (*.dxf)\0*.dxf\0")
    };
    let suffix = if options.view().flag(c"all") {
        c""
    } else {
        unsafe { PlanRef::from_raw(floor_data()) }.text(c"name")
    };
    let current = DrawingPath::current(&app());
    let extension: Vec<_> = format!(".{ext}").encode_utf16().collect();
    let Some(suggested) = export_name(&current, c"", suffix, &extension) else {
        return false;
    };
    let Some(path) = (unsafe { choose_file(suggested.units(), true, ext, filter) }) else {
        return true;
    };
    if !source.current() {
        return true;
    }
    let _cursor = WaitCursor::enter();
    if !source.current() {
        return true;
    }
    // SAFETY: all input buffers and settings are private to this export
    // and remain alive until the synchronous writer finishes.
    if dwg {
        unsafe { save_dwg(converter.as_mut_ptr(), path.as_ptr(), options.as_mut_ptr()) }
    } else {
        unsafe { write_drawing(&path, options.view()) }
    }
}

#[test]
fn changing_export_colors_preserves_the_indexed_version_and_full_size_options() {
    let drawing = json::Owned::empty_object();
    let fields = ExportFields {
        initial: DrawingChoice::default().options(drawing.view(), DXF_ALL_FILE),
        indexed: std::cell::Cell::new(false),
        indexed_version: std::cell::RefCell::new(c"AC1015".to_owned()),
    };
    let mut changes = json::Owned::empty_object();
    assert!(fields
        .revise(changes.view())
        .unwrap()
        .view()
        .is(c"version", c"AC1015"));
    changes.edit().set_flag(c"aci", false);
    let mut draft = fields.revise(changes.view()).unwrap();
    assert!(draft.view().is(c"version", c"AC1018"));
    changes.edit().set_text(c"version", c"AC1018");
    changes.edit().set_flag(c"aci", true);
    assert!(fields
        .revise(changes.view())
        .unwrap()
        .view()
        .is(c"version", c"AC1015"));
    let saved = DrawingChoice::accepted(draft.edit(), fields.indexed_version.into_inner());
    assert!(!saved.aci);
    assert_eq!(saved.version.as_c_str(), c"AC1015");
    assert!(draft.view().flag(c"all"));
    assert_eq!(draft.view().num(c"zoom"), 2.);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_layer_spelling_and_insertion_order_survive_reuse() {
        let mut layers = Layers::default();
        for (name, aci) in [(c"Roof", 5), (c"Framing", 8), (c"ROOF", 6), (c"roof", 6)] {
            layers.select(ascii_layer("", name));
            assert!(layers.record(aci));
        }
        assert_eq!(layers.rows.len(), 2);
        assert_eq!(layers.rows[0].name.as_c_str(), c"Roof");
        assert_eq!(layers.rows[0].aci, 6);
        assert_eq!(layers.rows[1].name.as_c_str(), c"Framing");
        assert!(!layers.record(-1));
        assert!(!layers.record(256));
    }

    #[test]
    fn layer_escapes_and_length_limit_preserve_complete_code_points() {
        assert_eq!(
            ascii_layer("  Floor 1 - ", c"\t A:B \nC").as_c_str(),
            c"Floor 1 - A_B C"
        );
        assert_eq!(ascii_layer("", c" \t ").as_c_str(), c"0");
        assert_eq!(
            ascii_layer("", c"é\u{1F3E0}").as_c_str(),
            c"\\U+00E9\\U+D83C\\U+DFE0"
        );
        let prefix = "a".repeat(237);
        assert_eq!(ascii_layer(&prefix, c"\u{1F3E0}").count_bytes(), 237);
        assert_eq!(limited_name(c"abcé", 4), "abc");
    }

    #[test]
    fn dxf_labels_keep_crlf_escapes_and_chunk_boundaries() {
        let (encoded, multi) = escaped_label(c"Unit 25%\r\n{é}\t\\U").unwrap();
        assert!(multi);
        assert_eq!(
            encoded.as_c_str(),
            c"Unit 25\\U+0025\\P\\{\\U+00E9\\} \\U+005CU"
        );
        let label = CString::new(format!("{}é{}", "x".repeat(247), "z".repeat(2))).unwrap();
        let (encoded, multi) = escaped_label(&label).unwrap();
        assert!(multi);
        assert_eq!(label_chunk(encoded.to_bytes()), 247);
        assert_eq!(&encoded.as_c_str()[247..], c"\\U+00E9zz");
        assert!(!escaped_label(c"abc").unwrap().1);
        assert!(escaped_label(&CString::new(vec![0xff]).unwrap()).is_none());
    }

    #[test]
    fn export_owns_options_and_closes_on_cancellation() {
        let options =
            json::Owned::from_bytes(br#"{"version":"AC1018","units":"mm","zoom":5,"fills":false}"#)
                .unwrap();
        let writer = DxfWriter::new(options.view()).unwrap();
        std::mem::drop(options);
        assert!(writer.modern);
        assert_eq!(writer.unit_code, 4);
        assert_eq!(writer.zoom, 5.0);
        assert!(!writer.fills);
        // SAFETY: null is the native cancellation signal and consumes this writer.
        assert!(!unsafe { dxf_finish(Box::into_raw(writer), null_mut()) });
    }

    #[test]
    fn export_budget_stops_a_single_overlong_record_before_writing() {
        let mut file = Entities::new().unwrap();
        file.length = MAX_BYTES as usize - 2;
        file.bytes(b"xx");
        assert!(!file.failed);
        file.print(format_args!("{}", "oversize"));
        assert!(file.failed);
        assert_eq!(file.length, MAX_BYTES as usize);
        assert_eq!(file.stream.buffer(), b"xx");
    }
    #[test]
    fn nonfinite_geometry_cannot_leave_a_partially_valid_export() {
        let options = json::Owned::empty_object();
        let mut w = DxfWriter::new(options.view()).unwrap();
        w.path(&[v(0., 1.), v(f64::NAN, 2.)], false, 0, u32::MAX, 1., 0);
        assert!(!w.ready());
        let mut w = DxfWriter::new(options.view()).unwrap();
        let mut vertices = [V3::default(); 3];
        vertices[1].y = f64::INFINITY;
        assert!(!w.triangle(&vertices, 0));
        assert!(!w.ready());
        w.spot(v(0., 0.), 1);
        assert_eq!(w.count, 1);
    }
    #[test]
    fn legacy_export_entry_points_reject_missing_storage() {
        let mut options = json::Owned::empty_object();
        // SAFETY: missing pointers and zero or negative lengths are permitted.
        unsafe {
            assert!(!dxf_shape(null_mut(), options.as_mut_ptr()));
            assert!(!dxf_face(null_mut(), std::ptr::null(), 0));
            let mut w = DxfWriter::new(options.view()).unwrap();
            dxf_path(&mut *w, std::ptr::null(), -1, true, 1, 2, 1., 0);
            dxf_pattern(&mut *w, std::ptr::null(), 0, 1, 0., 2., false);
            assert_eq!(w.count, 0);
        }
    }
}
