//! A raster or local client proposes geometry. Only the review dialog commits it.
use crate::*;
use std::ffi::{CStr, CString, OsString};
use std::io::{BufRead, Read, Write};
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
    process::CommandExt,
};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub(crate) fn decode(path: &DrawingPath, page: i32) -> Option<Vec<u8>> {
    let file = OsString::from_wide(path.units());
    let metadata = std::fs::metadata(&file).ok()?;
    if !metadata.is_file() || metadata.len() > (if page < 0 { 512 } else { 64 }) * 1024 * 1024 {
        return None;
    }
    let shell = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = Command::new(shell)
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            include_str!("../tools/read_drawing.ps1"),
        ])
        .env("HOMECRAFT_INPUT", file)
        .env(
            "HOMECRAFT_MODE",
            if page < 0 {
                "project"
            } else if page == 0 {
                "workspace"
            } else {
                "raster"
            },
        )
        .env("HOMECRAFT_PAGE", page.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let limit = if page < 0 {
        64 * 1024 * 1024
    } else if page == 0 {
        26 * 1024 * 1024
    } else {
        2048 * 2048 + 8
    };
    let pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.take(limit + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() <= limit as usize).then_some(bytes)
    });
    let timeout = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return reader.join().ok()?,
            Ok(Some(_)) => return None,
            Ok(None) if std::time::Instant::now() < timeout => {
                std::thread::sleep(std::time::Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Gap {
    offset: f64,
    width: f64,
    window: bool,
}
#[derive(Clone)]
struct Line {
    a: V,
    b: V,
    thickness: f64,
    gaps: Vec<Gap>,
    skip: bool,
}
impl Line {
    fn valid(&self) -> bool {
        let len = dist(self.a, self.b);
        [self.a.x, self.a.y, self.b.x, self.b.y]
            .iter()
            .all(|n| n.abs() <= 120000.)
            && (6.0..=120000.).contains(&len)
            && (1.0..=48.).contains(&self.thickness)
            && self.gaps.len() <= 32
            && self.gaps.iter().enumerate().all(|(i, g)| {
                (6.0..=360.).contains(&g.width)
                    && g.offset >= g.width / 2. + 1.
                    && g.offset <= len - g.width / 2. - 1.
                    && self.gaps[..i].iter().all(|other| {
                        (other.offset - g.offset).abs() >= (other.width + g.width) / 2. + 2.
                    })
            })
    }
    fn point(&self, d: f64) -> V {
        add(self.a, mul(unit(sub(self.b, self.a)), d))
    }
}
struct Raster {
    w: usize,
    h: usize,
    pixels: Vec<u32>,
}
impl Raster {
    fn read(bytes: &[u8]) -> Option<Self> {
        let w = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let h = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        if !(32..=2048).contains(&w) || !(32..=2048).contains(&h) || bytes.len() != 8 + w * h {
            return None;
        }
        Some(Self {
            w,
            h,
            pixels: bytes[8..].iter().map(|&n| u32::from(n) * 0x10101).collect(),
        })
    }
    fn trace(&self, scale: f64) -> Result<Vec<Line>, &'static str> {
        if !(0.005..=16.).contains(&scale) {
            return Err("Check the scale. Use a larger image or a shorter distance.");
        }
        struct Stroke {
            lo: usize,
            hi: usize,
            first: usize,
            last: usize,
        }
        let mut lines = Vec::new();
        for vertical in [false, true] {
            let (width, height) = if vertical {
                (self.h, self.w)
            } else {
                (self.w, self.h)
            };
            let ink = |x: usize, y: usize| {
                self.pixels[if vertical {
                    x * self.w + y
                } else {
                    y * self.w + x
                }] < 0xaaaaaa
            };
            let min = (24. / scale).ceil().max(10.) as usize;
            let mut strokes: Vec<Stroke> = vec![];
            for y in 0..height {
                let mut x = 0;
                while x < width {
                    if !ink(x, y) {
                        x += 1;
                        continue;
                    }
                    let lo = x;
                    while x < width && ink(x, y) {
                        x += 1
                    }
                    let hi = x - 1;
                    if x - lo < min {
                        continue;
                    }
                    // Collapse dark bands and pairs of parallel wall faces.
                    if let Some(s) = strokes.iter_mut().rev().find(|s| {
                        s.last != y
                            && (y - s.first) as f64 * scale <= 12.
                            && s.hi.min(hi).saturating_sub(s.lo.max(lo)) * 4
                                >= (s.hi - s.lo).max(hi - lo) * 3
                    }) {
                        s.last = y;
                        s.lo = s.lo.min(lo);
                        s.hi = s.hi.max(hi);
                    } else {
                        if strokes.len() >= 2048 {
                            return Err("Too much linework. Crop the drawing to one floor.");
                        }
                        strokes.push(Stroke {
                            lo,
                            hi,
                            first: y,
                            last: y,
                        });
                    }
                }
            }
            strokes.sort_by_key(|s| s.lo);
            let map = |x: f64, y: f64| {
                if vertical {
                    v(y * scale, x * scale)
                } else {
                    v(x * scale, y * scale)
                }
            };
            let mut used = vec![false; strokes.len()];
            for (i, s) in strokes.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let middle = (s.first + s.last) as f64 / 2.;
                let depth = (s.last + 1 - s.first) as f64 * scale;
                let mut line = Line {
                    a: map(s.lo as f64, middle),
                    b: map(s.hi as f64, middle),
                    thickness: if depth < 2. { 4.5 } else { depth.min(12.) },
                    gaps: vec![],
                    skip: depth < 1. && scale < 0.8,
                };
                let mut end = s.hi;
                for (j, t) in strokes.iter().enumerate().skip(i + 1) {
                    if used[j]
                        || t.lo <= end
                        || ((t.first + t.last) as f64 / 2. - middle).abs() * scale > 1.5
                    {
                        continue;
                    }
                    let gap = (t.lo - end) as f64 * scale;
                    if gap > 96. {
                        break;
                    }
                    if gap >= 18. {
                        let window = (s.first.saturating_sub(1)..=(s.last + 1).min(height - 1))
                            .any(|y| {
                                (end + 1..t.lo).filter(|&x| ink(x, y)).count() * 2 > t.lo - end
                            });
                        line.gaps.push(Gap {
                            offset: (end - s.lo) as f64 * scale + gap / 2.,
                            width: gap,
                            window,
                        });
                    }
                    end = t.hi;
                    line.b = map(end as f64, middle);
                    used[j] = true;
                }
                if line.valid() {
                    lines.push(line)
                }
                if lines.len() > 256 {
                    return Err("Over 256 walls. Crop the image or check the scale.");
                }
            }
        }
        // Meet perpendicular centerlines at corners and T junctions.
        let original = lines.clone();
        for l in &mut lines {
            let vertical = l.a.x == l.b.x;
            let axis = |p: V| if vertical { p.y } else { p.x };
            let cross = |p: V| if vertical { p.x } else { p.y };
            let old = l.a;
            for p in [&mut l.a, &mut l.b] {
                let mut nearest = None;
                let mut best = 9.;
                for o in &original {
                    if (o.a.x == o.b.x) == vertical
                        || cross(*p) < cross(o.a) - 8.
                        || cross(*p) > cross(o.b) + 8.
                    {
                        continue;
                    }
                    let delta = axis(o.a) - axis(*p);
                    if delta.abs() < best {
                        best = delta.abs();
                        nearest = Some(axis(o.a))
                    }
                }
                if let Some(n) = nearest {
                    if vertical {
                        p.y = n
                    } else {
                        p.x = n
                    }
                }
            }
            for g in &mut l.gaps {
                g.offset += axis(old) - axis(l.a)
            }
        }
        lines.retain(Line::valid);
        if lines.is_empty() {
            return Err("No long wall lines found. Check the scale and image contrast.");
        }
        Ok(lines)
    }
}

#[derive(Default, Clone)]
struct Proposal {
    lines: Vec<Line>,
    rooms: Vec<(V, CString)>,
}
const MAX_BYTES: usize = 1024 * 1024;
fn staging() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("HomeCraft")
            .join("Latest.hcplan"),
    )
}
fn units_of(p: &std::path::Path) -> Vec<u16> {
    p.as_os_str().encode_wide().collect()
}
fn only(node: PlanRef, keys: &[&CStr]) -> bool {
    node.kind() == OBJECT
        && node
            .children()
            .all(|x| x.key().is_some_and(|k| keys.contains(&k)))
}
fn number_at(node: PlanRef, key: &CStr) -> f64 {
    node.field(key).as_number(f64::NAN)
}
impl Proposal {
    fn parse(root: PlanRef) -> Result<Self, &'static str> {
        let mut out = Self::default();
        let walls = root.field(c"walls");
        let rooms = root.field(c"rooms");
        if !only(root, &[c"walls", c"rooms"])
            || walls.kind() != ARRAY
            || !(1..=256).contains(&walls.count())
            || (root.has(c"rooms") && (rooms.kind() != ARRAY || rooms.count() > 128))
        {
            return Err("Use 1 to 256 walls and up to 128 room labels.");
        }
        for w in walls.children() {
            if !only(w, &[c"x1", c"y1", c"x2", c"y2", c"thickness", c"openings"])
                || w.has(c"openings") && w.field(c"openings").kind() != ARRAY
            {
                return Err("Invalid wall fields.");
            }
            let mut l = Line {
                a: v(number_at(w, c"x1"), number_at(w, c"y1")),
                b: v(number_at(w, c"x2"), number_at(w, c"y2")),
                thickness: if w.has(c"thickness") {
                    number_at(w, c"thickness")
                } else {
                    4.5
                },
                gaps: vec![],
                skip: false,
            };
            for g in w.field(c"openings").children() {
                if !only(g, &[c"offset", c"width", c"kind"])
                    || !matches!(g.text(c"kind"),k if k==c"door"||k==c"window")
                {
                    return Err("Use door or window, offset and width for each opening.");
                }
                l.gaps.push(Gap {
                    offset: number_at(g, c"offset"),
                    width: number_at(g, c"width"),
                    window: g.is(c"kind", c"window"),
                });
            }
            if !l.valid() {
                return Err("Check wall sizes, opening widths, offsets and overlaps.");
            }
            out.lines.push(l);
        }
        for room in rooms.children() {
            let p = v(number_at(room, c"x"), number_at(room, c"y"));
            let name = room.text(c"name");
            if !only(room, &[c"x", c"y", c"name"])
                || !(p.x.abs() <= 120000. && p.y.abs() <= 120000.)
                || name.to_bytes().len() > 80
                || name.to_str().map_or(true, |s| {
                    s.trim().is_empty() || s.contains(char::is_control)
                })
            {
                return Err("Invalid room name or position.");
            }
            out.rooms.push((p, name.to_owned()));
        }
        Ok(out)
    }

    // Run the same room detection as the editor on a temporary level.
    // No editor state, filesystem access or active project is required.
    fn inspect(&self) -> Result<String, &'static str> {
        let mut model =
            json::Owned::from_bytes(br#"{"levels":[{"id":"L","height":108}],"walls":[]}"#).unwrap();
        for line in &self.lines {
            let i = WallSpec::new(c"L", c"wall", line.thickness)
                .import(&mut model.edit(), line.a, line.b)
                .ok_or("Duplicate or overlapping wall.")?;
            let wall = model.view().field(c"walls").at(i);
            if (length(wall.direction()) - dist(line.a, line.b)).abs() > 0.01 {
                return Err("Overlapping wall segments.");
            }
        }
        let faces = DetectedFaces::new(model.view(), c"L");
        if faces.limited() {
            return Err("Too many intersections.");
        }
        let mut labels = std::collections::HashSet::new();
        for (pos, _) in &self.rooms {
            let i = faces
                .room_at(*pos)
                .ok_or("A room label falls outside the closed rooms.")?;
            if !labels.insert(i) {
                return Err("More than one label in a room.");
            }
        }
        let mut text = format!(
            "Closed rooms {}. Unlabeled {}. Wall length {:.2} ft.",
            faces.rooms().len(),
            faces.rooms().len() - labels.len(),
            self.lines.iter().map(|l| dist(l.a, l.b)).sum::<f64>() / 12.
        );
        for (i, room) in faces.rooms().iter().take(128).enumerate() {
            text += &format!(
                " Room {} at ({:.1}, {:.1} in), {:.2} sq ft.",
                i + 1,
                room.label.x,
                room.label.y,
                room.area.abs() / 144.
            );
        }
        if faces.rooms().is_empty() {
            text += " No enclosed area. Check wall endpoints."
        }
        Ok(text)
    }

    fn preview_png(&self) -> Option<CString> {
        let _apartment = ComApartment::try_single_threaded()?;
        // SAFETY: the local imaging factory drops before the apartment.
        let factory = unsafe { imaging_factory() }?;
        const SIDE: i32 = 768;
        let mut pixels = vec![255u8; (SIDE * SIDE * 4) as usize];
        let mut lo = self.lines.first()?.a;
        let mut hi = lo;
        for p in self.lines.iter().flat_map(|l| [l.a, l.b]) {
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        }
        let center = mul(add(lo, hi), 0.5);
        let scale = 720. / (hi.x - lo.x).max(hi.y - lo.y).max(1.);
        let project = |p| add(v(384., 384.), mul(sub(p, center), scale));
        let mut stroke = |a: V, b: V, r: i32, color: [u8; 4]| {
            let delta = sub(b, a);
            let n = length(delta).ceil().max(1.) as i32;
            for i in 0..=n {
                let pt = add(a, mul(delta, i as f64 / n as f64));
                for y in (pt.y.round() as i32 - r).max(0)..=(pt.y.round() as i32 + r).min(SIDE - 1)
                {
                    for x in
                        (pt.x.round() as i32 - r).max(0)..=(pt.x.round() as i32 + r).min(SIDE - 1)
                    {
                        let j = ((y * SIDE + x) * 4) as usize;
                        pixels[j..j + 4].copy_from_slice(&color);
                    }
                }
            }
        };
        for line in &self.lines {
            let r = (line.thickness * scale / 2.).round().clamp(1., 8.) as i32;
            stroke(project(line.a), project(line.b), r, [55, 44, 33, 255]);
            for g in &line.gaps {
                stroke(
                    project(line.point(g.offset - g.width / 2.)),
                    project(line.point(g.offset + g.width / 2.)),
                    r,
                    if g.window {
                        [215, 133, 23, 255]
                    } else {
                        [12, 128, 229, 255]
                    },
                );
            }
        }
        for (p, _) in &self.rooms {
            stroke(project(*p), project(*p), 4, [70, 151, 30, 255])
        }
        with_rgb_png(&factory, SIDE, SIDE, &pixels, |bytes| {
            crate::textures::data_url(b"", bytes)
        })?
    }

    fn build(
        &self,
        plan: PlanRef,
        level: i32,
        library: PlanRef,
    ) -> Result<(json::Owned, usize), &'static str> {
        let mut result = plan
            .duplicate()
            .ok_or("Could not copy the current drawing.")?;
        let id = plan.field(c"levels").at(level).id();
        if id.is_empty()
            || plan
                .field(c"walls")
                .children()
                .any(|w| w.is(c"levelId", id))
        {
            return Err("Start with a floor that has no walls.");
        }
        let mut walls = vec![];
        for line in self.lines.iter().filter(|l| !l.skip) {
            if !line.valid() {
                return Err("Check wall sizes and openings.");
            }
            let i = WallSpec::new(id, c"wall", line.thickness)
                .import(&mut result.edit(), line.a, line.b)
                .ok_or("Overlapping walls. Skip or edit the duplicate line.")?;
            let w = result.view().field(c"walls").at(i);
            if (length(w.direction()) - dist(line.a, line.b)).abs() > 0.01 {
                return Err("Part of a wall overlaps another. Edit its endpoints.");
            }
            walls.push((line, i));
        }
        if walls.is_empty() {
            return Err("Keep at least one wall.");
        }
        let mut faces = DetectedFaces::new(result.view(), id);
        if faces.limited() {
            return Err("This drawing has too many intersections.");
        }
        for (line, i) in walls {
            for gap in &line.gaps {
                if !crate::openings::import_opening(
                    &mut result,
                    library,
                    &faces,
                    i,
                    gap.offset,
                    gap.width,
                    gap.window,
                ) {
                    return Err(
                        "An opening does not fit. Edit its size or distance from the wall start.",
                    );
                }
            }
        }
        for (pos, name) in &self.rooms {
            let room = faces.room_at(*pos).ok_or(
                "A room label is outside a closed room. Check the walls or correct the proposal.",
            )?;
            if !faces.rooms()[room].tag.is_null() {
                return Err("Two labels share a room. Correct the proposal.");
            }
            let mut tag = result.edit().into_new_entity(c"roomTags", Some(id));
            tag.set_text(c"name", name);
            tag.set_point(c"at", *pos);
            faces.set_tag(room, &mut tag);
        }
        Ok((result, faces.rooms().len()))
    }
}

const SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["walls"],"properties":{"walls":{"type":"array","minItems":1,"maxItems":256,"items":{"type":"object","additionalProperties":false,"required":["x1","y1","x2","y2"],"properties":{"x1":{"type":"number"},"y1":{"type":"number"},"x2":{"type":"number"},"y2":{"type":"number"},"thickness":{"type":"number","minimum":1,"maximum":48},"openings":{"type":"array","maxItems":32,"items":{"type":"object","additionalProperties":false,"required":["kind","offset","width"],"properties":{"kind":{"type":"string","enum":["door","window"]},"offset":{"type":"number"},"width":{"type":"number","minimum":6,"maximum":360}}}}}}},"rooms":{"type":"array","maxItems":128,"items":{"type":"object","additionalProperties":false,"required":["x","y","name"],"properties":{"x":{"type":"number"},"y":{"type":"number"},"name":{"type":"string","maxLength":80}}}}}}"#;
fn tool(name: &str, desc: &str) -> String {
    format!(
        r#"{{"name":"{name}","description":"{desc} Use wall centerlines in inches, x right and y down. Offset is the opening center from the wall start. Put one optional label inside each closed room.","inputSchema":{SCHEMA}}}"#
    )
}
fn rpc(bytes: &[u8], destination: Option<&std::path::Path>) -> Option<String> {
    let error = |id: &str, n: i32, msg: &str| {
        Some(format!(
            r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":{n},"message":"{msg}"}}}}"#
        ))
    };
    let Some(parsed) = json::Owned::from_bytes(bytes) else {
        return error("null", -32700, "Parse error");
    };
    let root = parsed.view();
    if !root.is(c"jsonrpc", c"2.0") || root.text(c"method").is_empty() {
        return error("null", -32600, "Invalid request");
    }
    if !root.has(c"id") {
        return None;
    }
    let id = root.field(c"id");
    if !matches!(id.kind(), NUMBER | STRING) {
        return error("null", -32600, "Invalid id");
    }
    let id = id.encode_bounded(4096)?;
    let id = std::str::from_utf8(id.as_bytes()).ok()?;
    let args = root.field(c"params");
    let result = match root.text(c"method").to_bytes() {
        b"initialize" => format!(
            r#"{{"protocolVersion":"2025-06-18","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"HomeCraft","version":"{}"}}}}"#,
            env!("CARGO_PKG_VERSION")
        ),
        b"ping" => "{}".to_string(),
        b"tools/list" => format!(
            r#"{{"tools":[{},{},{}]}}"#,
            tool("preview_floor_plan","Return a PNG with wall lengths, closed room areas and label checks. No files are written."),
            tool(
                "validate_floor_plan",
                "Check the sizes and placement of proposed walls and openings without saving."
            ),
            tool(
                "propose_floor_plan",
                "Replace the latest local proposal for review in HomeCraft. No drawing is changed."
            )
        ),
        b"tools/call" => {
            let preview=args.is(c"name",c"preview_floor_plan");
            let save = match args.text(c"name").to_bytes() {
                b"validate_floor_plan"|b"preview_floor_plan" => false,
                b"propose_floor_plan" => true,
                _ => return error(id, -32602, "Unknown tool"),
            };
            let data = args.field(c"arguments");
            let mut summary=String::new();
            let mut image=String::new();
            let (failed, msg) = match Proposal::parse(data).and_then(|p|{
                summary=p.inspect()?;
                if preview{
                    let png=p.preview_png().ok_or("Could not render preview.")?;
                    image=format!(r#",{{"type":"image","mimeType":"image/png","data":"{}"}}"#,png.to_string_lossy());
                    summary+=" Orange doors, blue windows and green label positions.";
                }
                Ok(p)
            }) {
                Err(s) => (true, s.to_string()),
                Ok(_)
                    if save
                        && !destination.is_some_and(|p| {
                            p.parent()
                                .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
                                && save_json(&units_of(p), data, MAX_BYTES)
                        }) =>
                {
                    (true, "Could not write the local proposal.".into())
                }
                Ok(p) => (
                    false,
                    format!(
                        "{} walls, {} openings, {} labels. {}",
                        p.lines.len(),
                        p.lines.iter().map(|l| l.gaps.len()).sum::<usize>(),
                        p.rooms.len(),
                        if save {
                            "Review the latest proposal in File > Create Floor Plan from PDF or Image."
                        } else {
                            "Dimensions checked. Review closing walls and labels in HomeCraft."
                        }
                    ),
                ),
            };
            format!(r#"{{"content":[{{"type":"text","text":"{msg} {summary}"}}{image}],"isError":{failed}}}"#)
        }
        _ => return error(id, -32601, "Method not found"),
    };
    Some(format!(
        r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#
    ))
}
fn serve(
    mut input: impl BufRead,
    mut output: impl Write,
    dest: Option<&std::path::Path>,
) -> std::io::Result<()> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input
            .by_ref()
            .take(MAX_BYTES as u64 + 1)
            .read_until(b'\n', &mut buf)?
            == 0
            || buf.len() > MAX_BYTES
        {
            return Ok(());
        }
        if let Some(reply) = rpc(&buf, dest) {
            writeln!(output, "{reply}")?;
            output.flush()?
        }
    }
}
pub fn serve_design_agent() -> i32 {
    i32::from(
        serve(
            std::io::stdin().lock(),
            std::io::stdout().lock(),
            staging().as_deref(),
        )
        .is_err(),
    )
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Review {
    image: Option<Raster>,
    original: Proposal,
    data: Proposal,
    marks: Vec<V>,
    scale: f64,
    selected: Option<usize>,
}
impl Review {
    fn frame(&self, r: tagRECT) -> (V, f64) {
        let (mut lo, mut hi) = (
            v(f64::INFINITY, f64::INFINITY),
            v(f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        if let Some(image) = &self.image {
            lo = v(0., 0.);
            hi = v(image.w as f64 * self.scale, image.h as f64 * self.scale)
        }
        for p in self.data.lines.iter().flat_map(|l| [l.a, l.b]) {
            lo.x = lo.x.min(p.x);
            lo.y = lo.y.min(p.y);
            hi.x = hi.x.max(p.x);
            hi.y = hi.y.max(p.y);
        }
        let size = sub(hi, lo);
        let width = r.right as f64;
        let height = r.bottom as f64;
        let factor = ((width - 14.) / size.x.max(1.))
            .min((height - 14.) / size.y.max(1.))
            .max(0.0001);
        (
            mul(sub(v(width, height), mul(add(lo, hi), factor)), 0.5),
            factor,
        )
    }
    fn paint(&self, dc: &mut gdi::SavedDc, r: tagRECT) {
        dc.fill(r, 0xffffff);
        let (origin, k) = self.frame(r);
        let point = |p: V| tagPOINT {
            x: (origin.x + p.x * k).round() as i32,
            y: (origin.y + p.y * k).round() as i32,
        };
        let mark = |dc: &mut gdi::SavedDc, p: tagPOINT, color| {
            dc.fill(
                tagRECT {
                    left: p.x - 3,
                    top: p.y - 3,
                    right: p.x + 4,
                    bottom: p.y + 4,
                },
                color,
            )
        };
        if let Some(img) = &self.image {
            let p = point(v(img.w as f64 * self.scale, img.h as f64 * self.scale));
            if let Some(bitmap) = gdi::Dib32::top_down(img.w as i32, img.h as i32, &img.pixels) {
                dc.stretch(
                    tagRECT {
                        left: origin.x.round() as i32,
                        top: origin.y.round() as i32,
                        right: p.x,
                        bottom: p.y,
                    },
                    bitmap,
                );
            }
            for &m in &self.marks {
                mark(dc, point(mul(m, self.scale)), 0x2040ef)
            }
        }
        for (i, l) in self.data.lines.iter().enumerate() {
            let chosen = self.selected == Some(i);
            let color = if chosen {
                0xea5014
            } else if l.skip {
                0x9c9c9c
            } else {
                0x529702
            };
            let a = point(l.a);
            let b = point(l.b);
            dc.line(a, b, color);
            if chosen {
                mark(dc, a, color);
                dc.line(
                    tagPOINT {
                        x: a.x + 1,
                        y: a.y + 1,
                    },
                    tagPOINT {
                        x: b.x + 1,
                        y: b.y + 1,
                    },
                    color,
                );
            }
            for g in &l.gaps {
                let color = if g.window { 0xbd3994 } else { 0x0079e3 };
                dc.line(
                    point(l.point(g.offset - g.width / 2.)),
                    point(l.point(g.offset + g.width / 2.)),
                    color,
                );
                mark(dc, point(l.point(g.offset)), color);
            }
        }
        for (p, _) in &self.data.rooms {
            mark(dc, point(*p), 0x323232)
        }
    }
    fn click(&mut self, w: DialogWindow) {
        let mut pt = tagPOINT::default();
        let mut rect = tagRECT::default();
        unsafe {
            let view = GetDlgItem(w.handle, 10);
            if GetCursorPos(&mut pt) == 0
                || ScreenToClient(view, &mut pt) == 0
                || GetClientRect(view, &mut rect) == 0
            {
                return;
            }
        }
        let (origin, k) = self.frame(rect);
        let p = mul(sub(v(pt.x as f64, pt.y as f64), origin), 1. / k);
        if !self.data.lines.is_empty() {
            self.selected = self
                .data
                .lines
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let u = unit(sub(l.b, l.a));
                    (
                        i,
                        dist(p, l.point(dot(sub(p, l.a), u).clamp(0., dist(l.a, l.b)))),
                    )
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0);
        } else if let Some(img) = &self.image {
            let q = mul(p, 1. / self.scale);
            if q.x >= 0. && q.y >= 0. && q.x < img.w as f64 && q.y < img.h as f64 {
                if self.marks.len() == 2 {
                    self.marks.clear()
                }
                self.marks.push(q)
            }
        }
    }
    fn trace(&mut self, w: DialogWindow) -> Result<(), &'static str> {
        let Some(image) = &self.image else {
            return Ok(());
        };
        let mut buf = [0; 32];
        let inches = String::from_utf16_lossy(w.read_child(13, &mut buf).unwrap_or_default())
            .trim()
            .parse::<f64>()
            .unwrap_or(0.);
        if self.marks.len() != 2 || dist(self.marks[0], self.marks[1]) < 5. || inches <= 0. {
            return Err("Mark two distinct points, then enter the known distance in inches.");
        }
        let scale = inches / dist(self.marks[0], self.marks[1]);
        self.data.lines = image.trace(scale)?;
        self.selected = Some(0);
        self.scale = scale;
        Ok(())
    }
    unsafe fn dispatch(&mut self, w: DialogWindow, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        if msg == 43 && wp == 10 {
            if let Some(item) = unsafe { w.draw_item(wp, lp) } {
                if let Some(mut dc) = unsafe { gdi::SavedDc::save(item.hDC) } {
                    self.paint(&mut dc, item.rcItem)
                }
                return 1;
            }
        }
        if !matches!(msg, 272 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { TextList::attach(w, 16) }) else {
            return 0;
        };
        let mut error = None;
        if msg == 272 {
            w.edit_limit(13, 26);
            if self.image.is_none() {
                w.child_text(11, wide_str!("Draft in inches"));
                w.child_text(12,wide_str!("Click a wall or select a row. The blue square marks the start of the selected wall."));
            }
        } else {
            match (wp & 65535, wp >> 16) {
                (1, _) if self.data.lines.iter().any(|l| !l.skip) => {
                    w.end(true);
                    return 1;
                }
                (2, _) => {
                    w.end(false);
                    return 1;
                }
                (10, 0) => self.click(w),
                (14, 0) => error = self.trace(w).err(),
                (16, 1) => self.selected = list.selected(1, self.data.lines.len()),
                (18, 0) => {
                    self.data = self.original.clone();
                    self.marks.clear();
                    self.scale = 1.;
                    self.selected = Some(0)
                }
                (id @ (17 | 19 | 20), 0) => {
                    if let Some(l) = self.selected.and_then(|i| self.data.lines.get_mut(i)) {
                        if id == 17 {
                            l.skip = !l.skip
                        } else {
                            error = unsafe { edit_line(w, l, id == 19) }.err()
                        }
                    }
                }
                _ => return 0,
            }
        }
        let mut kept = 0;
        let mut doors = 0;
        let mut windows = 0;
        let rows: Vec<_> = self
            .data
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if !l.skip {
                    kept += 1;
                    for g in &l.gaps {
                        if g.window {
                            windows += 1
                        } else {
                            doors += 1
                        }
                    }
                }
                wide(&format!(
                    "{}{}   {:.1}\"   {} gaps",
                    if l.skip { "Skip " } else { "" },
                    i + 1,
                    dist(l.a, l.b),
                    l.gaps.len()
                ))
            })
            .collect();
        if msg == 272 || wp & 65535 != 16 {
            list.refill(rows.iter().map(Vec::as_slice), 1, self.selected);
        }
        let edit = !rows.is_empty();
        for id in [17, 19, 20] {
            w.enable_child(id, edit)
        }
        w.enable_child(13, !edit && self.image.is_some());
        w.enable_child(14, !edit && self.marks.len() == 2);
        w.enable_child(1, kept > 0);
        let summary = if edit {
            format!("{kept} walls kept. {doors} doors (orange), {windows} windows (purple). Check each gap.\n{} room labels. Gray walls skipped.",self.data.rooms.len())
        } else {
            format!(
                "{} of 2 points marked.\nUse Reset to start over.",
                self.marks.len()
            )
        };
        w.child_text(15, &wide(error.unwrap_or(&summary)));
        w.child_text(21,if edit{&wide_str!("Click a wall to inspect it. Check the scale and all openings before adding.")[..]}else{&wide_str!("Use a straight, high-contrast drawing of one floor. Trace finds horizontal and vertical lines.")[..]});
        w.invalidate_child(10);
        1
    }
}
unsafe fn edit_line(w: DialogWindow, line: &mut Line, opening: bool) -> Result<(), &'static str> {
    let mut draft = json::Owned::empty_object();
    let mut fields = InspectorFields::default();
    let mut next = line.clone();
    let mut index = 0;
    let title = if opening {
        let mut rows: Vec<_> = line
            .gaps
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let text = CString::new(format!(
                    "{} {:.1}\" at {:.1}\"",
                    if g.window { "Window" } else { "Door" },
                    g.width,
                    g.offset
                ))
                .unwrap();
                ListChoice::new(&text, c"Edit or remove", i as i32, true)
            })
            .collect();
        rows.push(ListChoice::new(
            c"Add opening",
            c"Distance is from the start of the wall.",
            rows.len() as i32,
            rows.len() < 32,
        ));
        let choice = unsafe {
            ChoicePrompt::new(wide_str!("Wall Openings"), rows, 0, wide_str!("Choose"))
                .show(w.handle)
        };
        if choice < 0 {
            return Ok(());
        }
        index = choice as usize;
        let gap = line.gaps.get(index).copied().unwrap_or(Gap {
            width: 36.,
            offset: dist(line.a, line.b) / 2.,
            window: false,
        });
        let p = wide_str!("Opening");
        draft
            .edit()
            .set_text(c"kind", if gap.window { c"window" } else { c"door" });
        fields
            .add(p, c"kind", wide_str!("Type"), CHOICE)
            .options(c"door=Door|window=Window|remove=Remove opening");
        for (key, label, n) in [
            (c"offset", &wide_str!("Center from start")[..], gap.offset),
            (c"width", &wide_str!("Width")[..], gap.width),
        ] {
            draft.edit().set_number(key, n);
            fields.add(p, key, label, POSITIVE).range(n, 1., 120000.);
        }
        &wide_str!("Opening")[..]
    } else {
        for (key, label, n) in [
            (c"x1", &wide_str!("Start X")[..], line.a.x),
            (c"y1", &wide_str!("Start Y")[..], line.a.y),
            (c"x2", &wide_str!("End X")[..], line.b.x),
            (c"y2", &wide_str!("End Y")[..], line.b.y),
            (c"thickness", &wide_str!("Thickness")[..], line.thickness),
        ] {
            draft.edit().set_number(key, n);
            fields
                .add(wide_str!("Wall"), key, label, DISTANCE)
                .range(n, -120000., 120000.);
        }
        &wide_str!("Wall")[..]
    };
    if !unsafe {
        fields.edit_using(
            title,
            &mut draft,
            Inspector {
                owner: w.handle,
                ..Inspector::default()
            },
        )
    } {
        return Ok(());
    }
    let x = draft.view();
    if opening {
        if index < next.gaps.len() {
            next.gaps.remove(index);
        }
        if !x.is(c"kind", c"remove") {
            next.gaps.push(Gap {
                width: x.num(c"width"),
                offset: x.num(c"offset"),
                window: x.is(c"kind", c"window"),
            })
        }
    } else {
        next.a = v(x.num(c"x1"), x.num(c"y1"));
        next.b = v(x.num(c"x2"), x.num(c"y2"));
        next.thickness = x.num(c"thickness");
    }
    if !next.valid() {
        return Err("Edit rejected. Check dimensions and opening overlap. Thickness must be 1 to 48 inches.");
    }
    *line = next;
    Ok(())
}

unsafe fn run() -> Result<(), &'static str> {
    if app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
        return Err("Switch to plan view first.");
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    let level = app().level.get();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let floor = drawing.field(c"levels").at(level).id();
    if drawing
        .field(c"walls")
        .children()
        .any(|w| w.is(c"levelId", floor))
    {
        return Err("Use a new plan or an empty floor so existing walls stay intact.");
    }
    let mut path = None;
    if let Some(file) = staging().filter(|p| p.is_file()) {
        let prompt = ChoicePrompt::new(
            wide_str!("Create Floor Plan"),
            vec![
                ListChoice::new(
                    c"Choose a PDF, image or proposal",
                    c"Trace a floor plan or review an .hcplan file.",
                    0,
                    true,
                ),
                ListChoice::new(
                    c"Review latest local proposal",
                    c"From your connected design assistant.",
                    1,
                    true,
                ),
            ],
            0,
            wide_str!("Open"),
        );
        match unsafe { prompt.show(null_mut()) } {
            0 => {}
            1 => path = DrawingPath::new(&units_of(&file)),
            _ => return Ok(()),
        }
    }
    if path.is_none() {
        path = unsafe {
            choose_file(
                &[],
                false,
                "png",
                "Floor plans\0*.png;*.jpg;*.jpeg;*.bmp;*.tif;*.tiff;*.pdf;*.hcplan\0",
            )
        }
    }
    let Some(path) = path else { return Ok(()) };
    let mut data = Proposal::default();
    let mut image = None;
    if path.has_extension(".hcplan") {
        let json = read_bounded_json(path.units(), MAX_BYTES)
            .ok_or("Choose a valid proposal under 1 MB.")?;
        data = Proposal::parse(json.view())?;
    } else {
        let mut page = 1;
        if path.has_extension(".pdf") {
            let mut n = json::Owned::empty_object();
            n.edit().set_number(c"page", 1.);
            let mut fields = InspectorFields::default();
            fields
                .add(wide_str!("PDF"), c"page", wide_str!("Page number"), INTEGER)
                .range(1., 1., 10000.);
            if !unsafe { fields.edit(wide_str!("Choose PDF Page"), &mut n) } {
                return Ok(());
            }
            page = n.view().num(c"page") as i32;
        }
        image=Some(decode(&path,page).and_then(|v|Raster::read(&v)).ok_or("Could not read the image or page. Check the page number, file size (64 MB), and Windows PowerShell access.")?);
    }
    let mut state = Review {
        image,
        original: data.clone(),
        data,
        marks: vec![],
        scale: 1.,
        selected: Some(0),
    };
    loop {
        if !unsafe { mark.current() } || level != app().level.get() {
            return Ok(());
        }
        let (ok, review) = unsafe { run_form(app().main.get(), 242, state, Review::dispatch) };
        if ok != 1 || !unsafe { mark.current() } || level != app().level.get() {
            return Ok(());
        }
        state = review;
        let built = state
            .data
            .build(unsafe { PlanRef::from_raw(plan()) }, level, unsafe {
                PlanRef::from_raw(scene_library().data)
            });
        let (mut draft, count) = match built {
            Ok(value) => value,
            Err(msg) => {
                unsafe { notice(wide(msg).as_mut_ptr()) };
                continue;
            }
        };
        let mut text = format!(
            "Detected {count} closed rooms. Add the reviewed walls and openings to this floor?"
        );
        for (_, name) in &state.data.rooms {
            text.push_str("\n");
            text.push_str(&name.to_string_lossy());
            if text.len() > 640 {
                text.push_str("...");
                break;
            }
        }
        if unsafe {
            native_prompt(
                app().main.get(),
                wide(&text).as_mut_ptr(),
                wide_ptr!("Create Floor Plan"),
                36,
            )
        } != 6
        {
            continue;
        }
        if !unsafe { mark.current() } || level != app().level.get() {
            return Ok(());
        }
        // Transfer only the new entities. Existing objects keep their identities.
        let mut current = unsafe { PlanEdit::from_raw(plan()) };
        for key in [c"walls", c"openings", c"roomTags"] {
            let before = current.view().field(key).count() as usize;
            for row in draft.edit().field(key).take_rows().into_iter().skip(before) {
                current.default_array(key);
                if !current.field(key).append_owned(row) {
                    unsafe {
                        travel(app().doc.as_ptr(), 0);
                        select_one(null_mut());
                        refresh();
                    }
                    return Err("Could not insert the floor plan.");
                }
            }
        }
        app().action.set(fixed_text(c"Create Floor Plan"));
        unsafe {
            select_one(null_mut());
            changed(true);
            fit_plan();
            redraw()
        }
        return Ok(());
    }
}
pub(crate) unsafe fn show() {
    if let Err(msg) = unsafe { run() } {
        unsafe { notice(wide(msg).as_mut_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_joins_corners_and_finds_opening() {
        let mut r = Raster {
            w: 200,
            h: 160,
            pixels: vec![0xffffff; 32000],
        };
        for x in 10..191 {
            for y in 10..151 {
                if x < 15 || x > 185 || y > 145 || (y < 15 && !(50..85).contains(&x)) {
                    r.pixels[y * 200 + x] = 0;
                }
            }
        }
        let lines = r.trace(1.).unwrap();
        assert_eq!(lines.len(), 4);
        let gap = lines.iter().find_map(|l| l.gaps.first()).unwrap();
        assert_eq!(gap.width, 36.);
        assert!(!gap.window);
        assert!(r.trace(f64::NAN).is_err());
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"floor","height":108}],"walls":[],"openings":[],"roomTags":[]}"#,
        )
        .unwrap();
        let p = Proposal {
            lines,
            rooms: vec![(v(75., 75.), c"Office".into())],
        };
        let (draft, rooms) = p.build(plan.view(), 0, library.view()).unwrap();
        assert_eq!(rooms, 1);
        assert_eq!(
            draft.view().field(c"roomTags").at(0).text(c"name"),
            c"Office"
        );
        assert_eq!(draft.view().field(c"openings").at(0).text(c"kind"), c"door");
        assert_eq!(plan.view().field(c"walls").count(), 0);
        assert!(p.build(draft.view(), 0, library.view()).is_err());
    }
    #[test]
    fn sample_agent_preview() {
        let input=br#"{"id":3,"jsonrpc":"2.0","method":"tools/call","params":{"name":"preview_floor_plan","arguments":{"walls":[{"x1":0,"y1":0,"x2":120,"y2":0},{"x1":120,"y1":0,"x2":120,"y2":120},{"x1":120,"y1":120,"x2":0,"y2":120},{"x1":0,"y1":120,"x2":0,"y2":0}]}}}"#;
        let response = rpc(input, None).unwrap();
        let json = json::Owned::from_bytes(response.as_bytes()).unwrap();
        let content = json.view().field(c"result").field(c"content");
        assert!(content
            .at(0)
            .text(c"text")
            .to_string_lossy()
            .contains("Closed rooms 1"));
        assert!(content.at(1).text(c"data").to_bytes().starts_with(b"iVBOR"));
    }
    #[test]
    fn rejects_bad_proposals() {
        for walls in [
            r#"{"x1":1}"#,
            r#"{"x1":0,"y1":0,"x2":66,"y2":0,"openings":[{"kind":"door","offset":30,"width":24},{"kind":"window","offset":49,"width":24}]}"#,
            r#"{"x1":0,"y1":0,"x2":66,"y2":0,"path":"file"}"#,
        ] {
            let json =
                json::Owned::from_bytes(format!(r#"{{"walls":[{walls}]}}"#).as_bytes()).unwrap();
            assert!(Proposal::parse(json.view()).is_err());
        }
    }
    #[test]
    fn local_stdio_only_stages_the_proposal() {
        let input=br#"{"jsonrpc":"2.0","method":"initialize","id":1}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","method":"tools/list","id":"list"}
{"jsonrpc":"2.0","method":"tools/call","params":{"name":"propose_floor_plan","arguments":{"walls":[{"x1":0,"y1":0,"x2":72,"y2":0}]}},"id":2}
{"jsonrpc":"2.0","method":"tools/call","params":{"name":"propose_floor_plan","arguments":{"walls":[]}},"id":3}
"#;
        let path =
            std::env::temp_dir().join(format!("homecraft-{}-stdio.hcplan", std::process::id()));
        let mut out = vec![];
        serve(input.as_slice(), &mut out, Some(&path)).unwrap();
        let text = std::str::from_utf8(&out).unwrap();
        let replies: Vec<_> = text
            .lines()
            .map(|s| json::Owned::from_bytes(s.as_bytes()).expect(s))
            .collect();
        assert_eq!(replies.len(), 4);
        assert_eq!(replies[1].view().text(c"id"), c"list");
        assert_eq!(
            replies[1].view().field(c"result").field(c"tools").count(),
            3
        );
        assert!(
            !replies[2].view().field(c"result").flag(c"isError"),
            "{text}"
        );
        assert!(replies[3].view().field(c"result").flag(c"isError"));
        let saved = read_bounded_json(&units_of(&path), MAX_BYTES).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(Proposal::parse(saved.view()).unwrap().lines.len(), 1);
    }
}
