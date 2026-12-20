use crate::*;
use std::ffi::{CStr, CString};

/// Outputs of the C entry points hold at least this many bytes.
const TEXT_CAPACITY: usize = 64;
/// Typed angles must fit this buffer, including their terminator.
const ANGLE_CAPACITY: usize = 256;

/// `isspace` in the C locale, which also accepts a vertical tab.
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | 9..=13)
}

fn positive_degrees(d: f64) -> f64 {
    let d = d % 360.0;
    if d < 0.0 {
        d + 360.0
    } else {
        d
    }
}

fn spaces(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|&b| !is_space(b));
    &text[start.unwrap_or(text.len())..]
}

fn trimmed(text: &[u8]) -> &[u8] {
    let text = spaces(text);
    let end = text.iter().rposition(|&b| !is_space(b));
    &text[..end.map_or(0, |i| i + 1)]
}

/// Copy text into a C buffer of `TEXT_CAPACITY` bytes.
///
/// # Safety
/// `out` must be valid for writing that many bytes.
unsafe fn write_text(out: *mut i8, text: &str) {
    let n = text.len().min(TEXT_CAPACITY - 1);
    // SAFETY: the text and its terminator fit the caller's buffer.
    unsafe {
        core::ptr::copy_nonoverlapping(text.as_ptr(), out.cast(), n);
        out.add(n).write(0);
    }
}

/// Degree, minute and second marks, in the order they must be tried.
const ANGLE_UNITS: [&[&[u8]]; 3] = [
    &[
        b"DEGREES",
        b"DEGREE",
        b"DEG",
        b"D",
        b"\xc2\xb0",
        b"\xc2\xba",
    ],
    &[
        b"MINUTES",
        b"MINUTE",
        b"MIN",
        b"M",
        b"'",
        b"\xe2\x80\xb2",
        b"\xe2\x80\x99",
        b"\xe2\x80\x98",
    ],
    &[
        b"SECONDS",
        b"SECOND",
        b"SEC",
        b"S",
        b"\"",
        b"\xe2\x80\xb3",
        b"\xe2\x80\x9d",
        b"\xe2\x80\x9c",
    ],
];

fn unit_token(text: &[u8]) -> Option<(usize, &[u8])> {
    if let Some(rest) = text.strip_prefix(b"''") {
        return Some((2, rest));
    }
    if let Some(rest) = text.strip_prefix(b"`") {
        return Some((1, rest));
    }
    ANGLE_UNITS.iter().enumerate().find_map(|(i, names)| {
        let rest = names.iter().find_map(|name| text.strip_prefix(*name))?;
        Some((i, rest))
    })
}

/// The number at the start of typed text and whatever follows it.
fn leading_number(text: &[u8]) -> Option<(f64, &[u8])> {
    let mut buffer = [0u8; ANGLE_CAPACITY];
    let n = text.len().min(ANGLE_CAPACITY - 1);
    buffer[..n].copy_from_slice(&text[..n]);
    let input = CStr::from_bytes_until_nul(&buffer).ok()?;
    let (x, tail) = numeric_prefix(input)?;
    let used = input.to_bytes().len() - tail.len();
    Some((x, text.get(used..)?))
}

/// Unsigned degrees, minutes and seconds in uppercase text. Units may be left
/// out, but must stay in order.
fn dms(text: &[u8]) -> Option<f64> {
    let mut rest = text;
    let mut next = 0;
    let mut values = [0.0f64; 3];
    while let Some(first) = rest.first() {
        if next >= 3 || !(first.is_ascii_digit() || *first == b'.') {
            return None;
        }
        let (n, tail) = leading_number(rest)?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        let tail = spaces(tail);
        let (part, tail) = unit_token(tail).unwrap_or((next, tail));
        if part < next || (part != 0 && n >= 60.0) {
            return None;
        }
        values[part] = n;
        next = part + 1;
        rest = spaces(tail);
        if let [b'-' | b',', tail @ ..] = rest {
            rest = spaces(tail);
            if rest.is_empty() {
                return None;
            }
        }
    }
    (next > 0).then(|| values[0] + values[1] / 60.0 + values[2] / 3600.0)
}

/// An uppercase copy of a typed angle, unless it is missing or too long.
///
/// # Safety
/// `s` must be null or a terminated string.
unsafe fn angle_text(s: *const i8) -> Option<Vec<u8>> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller provides a terminated string.
    let bytes = unsafe { CStr::from_ptr(s) }.to_bytes();
    (bytes.len() < ANGLE_CAPACITY).then(|| bytes.to_ascii_uppercase())
}

/// The sign and magnitude text of an angle.
fn signed_angle(text: &[u8]) -> (f64, &[u8]) {
    match trimmed(text) {
        [b'-', rest @ ..] => (-1.0, spaces(rest)),
        [b'+', rest @ ..] => (1.0, spaces(rest)),
        rest => (1.0, rest),
    }
}

/// Preserve the distinction between malformed text (no output), a blank
/// angle (clear the output) and a parsed value outside the allowed range.
pub(crate) fn angle_degrees(bytes: &[u8]) -> Option<(f64, bool)> {
    if bytes.len() >= ANGLE_CAPACITY {
        return None;
    }
    let uppercase = bytes.to_ascii_uppercase();
    let (sign, text) = signed_angle(&uppercase);
    if text.iter().any(|b| matches!(b, b'-' | b',')) {
        return None;
    }
    if text.is_empty() {
        return Some((0.0, false));
    }
    let value = dms(text)? * sign;
    Some((value, value.abs() <= 10000000.0))
}

/// # Safety
/// The input is null or terminated. A non-null output must be writable.
#[no_mangle]
pub unsafe extern "C" fn read_angle_degrees(s: *mut i8, angle: *mut f64) -> bool {
    if s.is_null() || angle.is_null() {
        return false;
    }
    // SAFETY: the supplied input remains live until conversion finishes.
    let Some((value, ok)) = angle_degrees(unsafe { CStr::from_ptr(s) }.to_bytes()) else {
        return false;
    };
    unsafe { angle.write(value) };
    ok
}

fn dms_text(angle: f64) -> String {
    if !angle.is_finite() || angle.abs() > 10000000.0 {
        return "?".into();
    }
    let seconds = (angle.abs() * 3600.0).round() as i64;
    let sign = if angle < 0.0 && seconds != 0 { "-" } else { "" };
    let (d, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if s != 0 {
        format!("{sign}{d}\u{b0}{m}'{s}\"")
    } else if m != 0 {
        format!("{sign}{d}\u{b0}{m}'")
    } else {
        format!("{sign}{d}\u{b0}")
    }
}

#[no_mangle]
pub unsafe extern "C" fn format_dms(out: *mut i8, angle: f64) {
    // SAFETY: the caller provides the 64-byte buffer.
    unsafe { write_text(out, &dms_text(angle)) }
}

/// Clockwise degrees from north for a quadrant bearing, azimuth or compass
/// direction in uppercase text.
fn parse_bearing(text: &[u8]) -> Option<f64> {
    let text = trimmed(text);
    match text {
        b"N" | b"NORTH" => return Some(0.0),
        b"E" | b"EAST" => return Some(90.0),
        b"S" | b"SOUTH" => return Some(180.0),
        b"W" | b"WEST" => return Some(270.0),
        _ => {}
    }
    if let [from @ (b'N' | b'S'), angle @ .., to @ (b'E' | b'W')] = text {
        let angle = trimmed(angle);
        let a = if angle.is_empty() { 0.0 } else { dms(angle)? };
        if a > 90.0 {
            return None;
        }
        return Some(positive_degrees(match (from, to) {
            (b'N', b'E') => a,
            (b'N', _) => -a,
            (_, b'E') => 180.0 - a,
            _ => 180.0 + a,
        }));
    }
    let azimuth = text
        .strip_prefix(b"AZIMUTH")
        .or_else(|| text.strip_prefix(b"AZ"));
    let text = match azimuth.map(spaces) {
        Some([b'.' | b'=' | b':', rest @ ..]) => spaces(rest),
        Some(rest) => rest,
        None => text,
    };
    dms(text).filter(|&a| a <= 360.0).map(positive_degrees)
}

#[no_mangle]
pub unsafe extern "C" fn read_bearing(s: *mut i8, angle: *mut f64) -> bool {
    if angle.is_null() {
        return false;
    }
    // SAFETY: callers pass a terminated string or null.
    let text = unsafe { angle_text(s) };
    let Some(degrees) = text.and_then(|text| parse_bearing(&text)) else {
        return false;
    };
    // SAFETY: `angle` is not null, and callers pass a valid number.
    unsafe { angle.write(degrees) };
    true
}

#[no_mangle]
pub extern "C" fn survey_leg(bearing: f64, distance: f64, north: f64) -> V {
    let r: f64 = ((bearing + north) * 3.141592653589793f64) / 180.0f64;
    return mul(v(sin(r), -cos(r)), distance);
}

fn bearing_text(d: V, north: f64) -> String {
    let heading = atan2(d.x, -d.y) * 180.0 / 3.141592653589793 - north;
    let deg = positive_degrees((positive_degrees(heading) * 3600.0).round() / 3600.0);
    let north = deg <= 90.0 || deg >= 270.0;
    let east = deg <= 180.0;
    let angle = match (north, east) {
        (true, true) => deg,
        (true, false) => 360.0 - deg,
        (false, _) => (180.0 - deg).abs(),
    };
    let seconds = (angle * 3600.0).round() as i32;
    format!(
        "{} {}\u{b0}{:02}'{:02}\" {}",
        if north { 'N' } else { 'S' },
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        if east { 'E' } else { 'W' },
    )
}

#[no_mangle]
pub unsafe extern "C" fn format_bearing(d: V, north: f64, out: *mut i8) {
    // SAFETY: the caller provides the 64-byte buffer.
    unsafe { write_text(out, &bearing_text(d, north)) }
}

#[no_mangle]
pub unsafe extern "C" fn survey_distance(s: *mut i8, metric: bool, length0: *mut f64) -> bool {
    if s.is_null() {
        return false;
    }
    // SAFETY: callers pass a terminated string.
    let bare = unsafe { CStr::from_ptr(s) }
        .to_bytes()
        .iter()
        .all(|&b| b.is_ascii_digit() || is_space(b) || matches!(b, b'.' | b','));
    // SAFETY: the same string; a null result is refused here.
    if !unsafe { read_length(s, if metric { METERS } else { INCHES }, length0) } {
        return false;
    }
    // SAFETY: `read_length` succeeded, so it wrote through this pointer.
    let inches = unsafe { &mut *length0 };
    if !metric && bare {
        *inches *= 12.0;
    }
    *inches > 0.0 && *inches < 10000000.0
}

const SURVEY_COLUMNS: usize = 64;
const SURVEY_SAMPLES: usize = 20;
const SURVEY_LIMIT: usize = 50000;
const SURVEY_LINE: usize = 8192;
/// Longest column heading kept for the import dialog, in bytes.
const SURVEY_HEADING: usize = 111;
const AXES: [&CStr; 3] = [c"x", c"y", c"z"];

/// One value per column, or NaN where the cell is not a plain number.
type Row = [f64; SURVEY_COLUMNS];

#[derive(Copy, Clone, Default)]
struct RowState {
    columns: usize,
    skipped: i32,
    delimiter: Option<u8>,
    first_row: bool,
}

/// The layout found in the first rows of a file.
#[derive(Default)]
struct SurveyFile {
    axis: [Option<usize>; 3],
    rows: RowState,
    headings: Vec<CString>,
}

/// Split a line into trimmed cells without their quotes. A space delimiter
/// means any run of white space. Cells past the last slot are ignored.
fn columns<'a>(line: &'a [u8], delimiter: u8, cells: &mut [&'a [u8]]) -> usize {
    let mut rest = line;
    let mut n = 0;
    for slot in cells {
        let mut quoted = false;
        let split = rest.iter().position(|&b| {
            quoted ^= b == b'"';
            let separates = if delimiter == b' ' {
                is_space(b)
            } else {
                b == delimiter
            };
            separates && !quoted
        });
        let cell = trimmed(&rest[..split.unwrap_or(rest.len())]);
        *slot = match cell {
            [b'"', inner @ .., b'"'] => inner,
            _ => cell,
        };
        n += 1;
        let Some(split) = split else {
            break;
        };
        rest = &rest[split + 1..];
        if delimiter == b' ' {
            rest = spaces(rest);
        }
    }
    n
}

fn header_axis(heading: &[u8]) -> Option<usize> {
    let name: Vec<u8> = heading
        .iter()
        .filter(|b| b.is_ascii_alphabetic())
        .take(63)
        .map(u8::to_ascii_lowercase)
        .collect();
    match name.as_slice() {
        b"x" | b"easting" | b"east" | b"e" | b"lon" | b"longitude" => Some(0),
        b"y" | b"northing" | b"north" | b"n" | b"lat" | b"latitude" => Some(1),
        b"z" | b"elevation" | b"elev" | b"el" | b"height" | b"h" | b"alt" | b"altitude" => Some(2),
        _ => None,
    }
}

fn survey_delimiter(line: &[u8]) -> u8 {
    let (mut tabs, mut commas, mut semicolons) = (0, 0, 0);
    let mut quoted = false;
    for &b in line {
        match b {
            b'"' => quoted = !quoted,
            b'\t' if !quoted => tabs += 1,
            b',' if !quoted => commas += 1,
            b';' if !quoted => semicolons += 1,
            _ => {}
        }
    }
    if tabs != 0 && tabs >= commas && tabs >= semicolons {
        b'\t'
    } else if commas != 0 && commas >= semicolons {
        b','
    } else if semicolons != 0 {
        b';'
    } else {
        b' '
    }
}

/// A finite decimal number filling the whole cell. Names such as `inf`, hex
/// digits and trailing units are not coordinates.
fn survey_number(cell: &[u8]) -> Option<f64> {
    let cell = trimmed(cell);
    let plain = |b: &u8| matches!(b, b'0'..=b'9' | b'.' | b'+' | b'-' | b'e' | b'E');
    if !cell.iter().all(plain) {
        return None;
    }
    let x: f64 = core::str::from_utf8(cell).ok()?.parse().ok()?;
    x.is_finite().then_some(x)
}

/// Read one line, returning whether it holds at least three numbers. A first
/// line without them is passed to `on_header` instead of being skipped.
fn parse_row(
    line: &[u8],
    state: &mut RowState,
    values: &mut Row,
    on_header: &mut dyn FnMut(&[&[u8]]),
) -> bool {
    let mut line = trimmed(line);
    if let Some(rest) = line.strip_prefix(b"\xef\xbb\xbf") {
        line = spaces(rest);
    }
    if line.is_empty() || line.starts_with(b"#") || line.starts_with(b"//") {
        return false;
    }
    let delimiter = *state
        .delimiter
        .get_or_insert_with(|| survey_delimiter(line));
    let mut cells: [&[u8]; SURVEY_COLUMNS] = [&[]; SURVEY_COLUMNS];
    let n = columns(line, delimiter, &mut cells);
    let cells = &cells[..n];
    state.columns = state.columns.max(n);
    values.fill(f64::NAN);
    let mut valid = 0;
    for (value, cell) in values.iter_mut().zip(cells) {
        if let Some(x) = survey_number(cell) {
            *value = x;
            valid += 1;
        }
    }
    let first = !core::mem::replace(&mut state.first_row, true);
    if valid >= 3 {
        return true;
    }
    if first && valid < n.min(3) {
        on_header(cells);
    } else {
        state.skipped = state.skipped.saturating_add(1);
    }
    false
}

trait SurveyInput: std::io::Read {
    fn restart(&mut self) -> bool;
}

impl SurveyInput for std::fs::File {
    fn restart(&mut self) -> bool {
        std::io::Seek::rewind(self).is_ok()
    }
}

/// Read one physical line at a time, with the same payload limit as the
/// desktop import. Drain excess bytes without growing the line buffer.
struct SurveyRows<'a> {
    input: std::io::BufReader<&'a mut dyn SurveyInput>,
    buffer: Vec<u8>,
}

impl<'a> SurveyRows<'a> {
    fn new(file: &'a mut dyn SurveyInput) -> Self {
        Self {
            input: std::io::BufReader::new(file),
            buffer: Vec::with_capacity(SURVEY_LINE),
        }
    }

    fn next(
        &mut self,
        state: &mut RowState,
        values: &mut Row,
        on_header: &mut dyn FnMut(&[&[u8]]),
    ) -> std::io::Result<bool> {
        use std::io::{BufRead, Read};
        loop {
            self.buffer.clear();
            let n = (&mut self.input)
                .take((SURVEY_LINE - 1) as u64)
                .read_until(b'\n', &mut self.buffer)?;
            if n == 0 {
                return Ok(false);
            }
            if n == SURVEY_LINE - 1 && !self.buffer.ends_with(b"\n") {
                self.input.skip_until(b'\n')?;
                state.skipped = state.skipped.saturating_add(1);
                continue;
            }
            let line = self.buffer.split(|&b| b == 0).next().unwrap_or_default();
            if parse_row(line, state, values, on_header) {
                return Ok(true);
            }
        }
    }
}

/// Columns for east, north and elevation when the headings do not name them
/// all. Whole numbers ahead of three others are point, north, east, elevation.
fn guess_axes(samples: &[Row], columns: usize) -> [usize; 3] {
    let numeric: Vec<usize> = (0..columns)
        .filter(|&k| samples.iter().all(|row| row[k].is_finite()))
        .collect();
    let ids = samples.iter().all(|row| row[0] == row[0].floor());
    if let [0, north, east, z, ..] = numeric[..] {
        if ids {
            return [east, north, z];
        }
    }
    core::array::from_fn(|i| numeric.get(i).copied().unwrap_or(i))
}

/// Work out the layout from the first rows, then rewind.
fn survey_guess(file: &mut dyn SurveyInput) -> Option<SurveyFile> {
    let mut rows = SurveyRows::new(file);
    let mut info = SurveyFile::default();
    let mut samples: Vec<Row> = Vec::with_capacity(SURVEY_SAMPLES);
    let mut row: Row = [0.0; SURVEY_COLUMNS];
    let (axis, headings) = (&mut info.axis, &mut info.headings);
    let mut on_header = |cells: &[&[u8]]| {
        for (k, cell) in cells.iter().enumerate() {
            let shown = &cell[..cell.len().min(SURVEY_HEADING)];
            headings.push(CString::new(shown).unwrap_or_default());
            if let Some(i) = header_axis(cell) {
                axis[i].get_or_insert(k);
            }
        }
    };
    while samples.len() < SURVEY_SAMPLES
        && rows.next(&mut info.rows, &mut row, &mut on_header).ok()?
    {
        samples.push(row);
    }
    if samples.is_empty() || !file.restart() {
        return None;
    }
    if info.axis.contains(&None) {
        info.axis = guess_axes(&samples, info.rows.columns).map(Some);
    }
    info.rows.first_row = false;
    info.rows.skipped = 0;
    Some(info)
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum SurveyError {
    Reread,
    Column,
    SharedColumn,
    Limit,
    Read,
    Empty,
    Outside,
}

impl SurveyError {
    fn message(self) -> *mut u16 {
        match self {
            Self::Reread => wide_ptr!("Cannot reread this survey file."),
            Self::Column => wide_ptr!("Choose a valid column for each coordinate."),
            Self::SharedColumn => {
                wide_ptr!("Choose separate columns for easting, northing and elevation.")
            }
            Self::Limit => {
                wide_ptr!("More than 50,000 elevation points. Choose a smaller survey.")
            }
            Self::Read => wide_ptr!("Unable to read the survey file."),
            Self::Empty => wide_ptr!("No complete rows with these columns."),
            Self::Outside => {
                wide_ptr!("Survey coordinates are outside the plan. Choose a centered placement.")
            }
        }
    }
}

#[derive(Copy, Clone)]
struct SurveyPoint {
    p: V,
    z: f64,
}

#[derive(Default)]
struct SurveyCloud {
    data: Vec<SurveyPoint>,
    /// Extent before placement. Unlike `bounds`, it has no size limit.
    raw: Option<(V, V)>,
    bounds: Bounds,
    low: f64,
    high: f64,
    skipped: i32,
    outside: bool,
    distant: bool,
    error: Option<SurveyError>,
}

/// How a row of the file becomes a plan position in inches.
#[derive(Copy, Clone)]
struct SurveyTransform {
    axis: [usize; 3],
    scale: f64,
    north_up: bool,
}

impl SurveyTransform {
    /// None when a coordinate is missing or beyond any usable position.
    fn apply(&self, row: &Row) -> Option<SurveyPoint> {
        let [x, y, z] = self.axis.map(|k| row[k]);
        let y_scale = if self.north_up {
            -self.scale
        } else {
            self.scale
        };
        let (p, z) = (v(x * self.scale, y * y_scale), z * self.scale);
        let usable = (p.x + p.y + z).is_finite()
            && z.abs() <= 10000000.0
            && p.x.abs() <= 1000000000000.0
            && p.y.abs() <= 1000000000000.0;
        usable.then_some(SurveyPoint { p, z })
    }
}

fn round_hundredths(x: f64) -> f64 {
    (x * 100.0 + 0.5).floor() / 100.0
}

impl SurveyCloud {
    fn add_row(&mut self, row: &Row, transform: &SurveyTransform) -> Result<(), SurveyError> {
        let Some(point) = transform.apply(row) else {
            self.skipped = self.skipped.saturating_add(1);
            return Ok(());
        };
        let far = |k: usize| row[transform.axis[k]].abs() > 20000.0;
        if self.data.len() < 50 && (far(0) || far(1)) {
            self.distant = true;
        }
        if self.data.len() >= SURVEY_LIMIT {
            return Err(SurveyError::Limit);
        }
        let q = point.p;
        let (lo, hi) = self.raw.unwrap_or((q, q));
        self.raw = Some((
            v(fmin(lo.x, q.x), fmin(lo.y, q.y)),
            v(fmax(hi.x, q.x), fmax(hi.y, q.y)),
        ));
        self.data.push(point);
        Ok(())
    }

    /// Center the points on `origin`, or keep their coordinates.
    fn place(&mut self, origin: Option<V>) -> Result<(), SurveyError> {
        let Some((lo, hi)) = self.raw else {
            return Err(SurveyError::Empty);
        };
        let shift = origin.map(|origin| sub(origin, mul(add(lo, hi), 0.5)));
        self.low = f64::INFINITY;
        self.high = f64::NEG_INFINITY;
        for point in &mut self.data {
            let q = shift.map_or(point.p, |shift| add(point.p, shift));
            self.outside |= q.x.abs() > 10000000.0 || q.y.abs() > 10000000.0;
            if shift.is_some() {
                point.p = v(round_hundredths(q.x), round_hundredths(q.y));
                point.z = round_hundredths(point.z);
            }
            crate::geometry::grow(&mut self.bounds, point.p);
            self.low = self.low.min(point.z);
            self.high = self.high.max(point.z);
        }
        if self.outside {
            Err(SurveyError::Outside)
        } else {
            Ok(())
        }
    }
}

/// Inches in one unit of the file.
fn survey_scale(options: PlanRef<'_>) -> f64 {
    match options.text(c"unit").to_bytes() {
        b"usft" => 12.000024000048,
        b"m" => 1.0 / 0.0254,
        b"mm" => 1.0 / 25.4,
        b"in" => 1.0,
        _ => 12.0,
    }
}

/// A chosen column, stored from 1 as a number or as the text of a list row.
fn survey_axis(options: PlanRef<'_>, axis: &CStr, fallback: Option<usize>) -> Option<usize> {
    let value = options.field(axis);
    let x: f64 = match value.kind() {
        STRING => {
            let digits = value.as_text().to_bytes();
            if !digits.iter().all(u8::is_ascii_digit) {
                return None;
            }
            core::str::from_utf8(digits).ok()?.parse().ok()?
        }
        NUMBER => options.num(axis),
        _ => return fallback,
    };
    let valid = x >= 1.0 && x <= SURVEY_COLUMNS as f64 && x.floor() == x;
    valid.then(|| x as usize - 1)
}

struct SurveyChoices {
    axis: [Option<usize>; 3],
    scale: f64,
    north_up: bool,
    origin: Option<V>,
}

impl SurveyChoices {
    fn read(options: PlanRef<'_>, source: &SurveyFile) -> Self {
        let center = if options.field(c"place").is_null() {
            options.flag(c"center")
        } else {
            !options.is(c"place", c"keep")
        };
        Self {
            axis: std::array::from_fn(|i| survey_axis(options, AXES[i], source.axis[i])),
            scale: survey_scale(options),
            north_up: options.option(c"northUp", true),
            origin: center.then(|| {
                options.point(if options.is(c"place", c"view") {
                    c"view"
                } else {
                    c"origin"
                })
            }),
        }
    }
}

/// Collect the positions and heights before changing the plan. The
/// optional summary receives even partial results for a failed scan.
fn scan_cloud(
    file: &mut dyn SurveyInput,
    source: &SurveyFile,
    choices: SurveyChoices,
    out: &mut SurveyCloud,
    mut summary: PlanEdit<'_>,
) -> Result<(), SurveyError> {
    if !file.restart() {
        return Err(SurveyError::Reread);
    }
    let mut state = source.rows;
    let mut axis = [0; 3];
    for (i, key) in AXES.into_iter().enumerate() {
        axis[i] = choices.axis[i]
            .filter(|&k| k < state.columns)
            .ok_or(SurveyError::Column)?;
        summary.set_number(key, (axis[i] + 1) as f64);
    }
    if axis[0] == axis[1] || axis[1] == axis[2] || axis[2] == axis[0] {
        return Err(SurveyError::SharedColumn);
    }
    let transform = SurveyTransform {
        axis,
        scale: choices.scale,
        north_up: choices.north_up,
    };
    let mut rows = SurveyRows::new(file);
    let mut row = [0.; SURVEY_COLUMNS];
    let status = loop {
        match rows.next(&mut state, &mut row, &mut |_| {}) {
            Ok(false) => break Ok(()),
            Err(_) => break Err(SurveyError::Read),
            Ok(true) => {
                if let Err(error) = out.add_row(&row, &transform) {
                    out.skipped = 0;
                    summary.set_flag(c"limited", true);
                    return Err(error);
                }
            }
        }
    };
    out.skipped = out.skipped.saturating_add(state.skipped);
    summary.set_number(c"skipped", out.skipped as f64);
    summary.set_number(c"columns", state.columns as f64);
    status?;
    out.place(choices.origin)
}

fn append_survey(mut terrain: PlanEdit<'_>, points: &[SurveyPoint]) {
    for point in points {
        let mut row = terrain.append_entity(c"points", None);
        row.set_point(c"p", point.p);
        row.set_number(c"z", point.z);
    }
}

/// # Safety
/// The native caller lends an open readable CRT stream for the duration
/// of the call. Options are readable and summary is writable, or either
/// can be null. They may be the same object. Clearing summary fields
/// must not destroy the options root. The caller owns the point list.
#[no_mangle]
pub unsafe extern "C" fn survey_points(
    file: *mut c_void,
    options: *mut Json,
    summary: *mut Json,
) -> *mut Json {
    // This adapter cannot escape into the desktop dialog or take ownership
    // of the host's file. Each read is bounded by the supplied slice.
    struct BorrowedFile(std::ptr::NonNull<c_void>);
    impl std::io::Read for BorrowedFile {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if buffer.is_empty() {
                return Ok(0);
            }
            // SAFETY: the caller keeps this CRT stream open and exclusive.
            let file = self.0.as_ptr();
            let n = unsafe { fread(buffer.as_mut_ptr().cast(), 1, buffer.len(), file) };
            if n == 0 && unsafe { ferror(file) } != 0 {
                return Err(std::io::Error::other("Cannot read survey"));
            }
            Ok(n)
        }
    }
    impl SurveyInput for BorrowedFile {
        fn restart(&mut self) -> bool {
            // SAFETY: this adapter only exists inside the host's loan.
            unsafe { fseek(self.0.as_ptr(), 0, 0) == 0 }
        }
    }

    {
        let mut output = unsafe { PlanEdit::from_raw(summary) };
        for key in [c"x", c"y", c"z", c"skipped", c"columns", c"limited"] {
            output.unset(key);
        }
    }
    let Some(stream) = std::ptr::NonNull::new(file) else {
        return null_mut();
    };
    let mut reader = BorrowedFile(stream);
    let Some(info) = survey_guess(&mut reader) else {
        return null_mut();
    };
    let choices = SurveyChoices::read(unsafe { PlanRef::from_raw(options) }, &info);
    let mut cloud = SurveyCloud::default();
    let output = unsafe { PlanEdit::from_raw(summary) };
    if scan_cloud(&mut reader, &info, choices, &mut cloud, output).is_err() {
        return null_mut();
    }
    let mut owner = json::Owned::empty_object();
    append_survey(owner.edit(), &cloud.data);
    owner
        .into_field(c"points")
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// Use the editing thread and a live document. View and floor changes
/// can run commands synchronously, including ones that replace the plan.
pub(crate) unsafe fn navigate_site() -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    let generation = tool_generation();
    if app().view.get() != PLAN_VIEW {
        unsafe { show_view(PLAN_VIEW) };
        if !editor_available()
            || app().view.get() != PLAN_VIEW
            || !mark.on_floor(app().level.get()).current()
            || generation != tool_generation()
        {
            return false;
        }
    }
    let plan_view = unsafe { PlanRef::from_raw(plan()) };
    let identity = first_site_floor(plan_view).as_ptr().cast_mut();
    let Some(index) = plan_view.field(c"levels").child_index(identity) else {
        return false;
    };
    if index == app().level.get() {
        return true;
    }
    let Some(target) = DrawingRow::capture(plan_view, c"levels", identity) else {
        return false;
    };
    let view = ViewMark::capture();
    unsafe { change_floor(index) };
    view.current()
        && generation == tool_generation()
        && target
            .on_floor(index)
            .locate(unsafe { PlanRef::from_raw(plan()) })
            == Some(index)
}

/// # Safety
/// Requires an active document and desktop on the editing thread.
#[no_mangle]
pub unsafe extern "C" fn show_site() {
    unsafe { navigate_site() };
}

struct SurveyImport {
    file: std::fs::File,
    info: SurveyFile,
    cloud: SurveyCloud,
    stamp: u64,
    existing: i32,
}

/// Rescan when the choices change. Returns a message, or null if importable.
unsafe fn survey_update(d: &mut SurveyImport, options: *mut Json) -> *mut u16 {
    const KEYS: [&CStr; 8] = [
        c"x", c"y", c"z", c"unit", c"place", c"northUp", c"origin", c"view",
    ];
    let stamp = KEYS.iter().fold(0, |stamp, key| {
        json_stamp(stamp, get(options, key.as_ptr().cast_mut()))
    });
    if stamp != d.stamp || (d.cloud.data.is_empty() && d.cloud.error.is_none()) {
        d.stamp = stamp;
        d.cloud = SurveyCloud::default();
        d.cloud.error = scan_cloud(
            &mut d.file,
            &d.info,
            SurveyChoices::read(PlanRef::from_raw(options), &d.info),
            &mut d.cloud,
            PlanEdit::missing(),
        )
        .err();
    }
    if let Some(error) = d.cloud.error {
        return error.message();
    }
    if !flag(options, c"replace".as_ptr().cast_mut())
        && d.existing as usize + d.cloud.data.len() > SURVEY_LIMIT
    {
        return wide_ptr!("More than 50,000 points in total. Choose Replace elevation points or use a smaller survey.");
    }
    return null_mut::<u16>();
}

unsafe extern "C" fn survey_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let d: *mut SurveyImport = context as *mut SurveyImport;
    // SAFETY: the dialog passes back the import, which nothing else is using.
    let error: *mut u16 = survey_update(&mut *d, draft);
    let cloud: &SurveyCloud = &(*d).cloud;
    let points = cloud.data.as_slice();
    theme_fill(dc, &raw mut r, ui_colors().field);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_colors().text);
    InflateRect(&raw mut r, -8i32, -8i32);
    if !error.is_null() {
        DrawTextW(dc, error, -1i32, &raw mut r, ((1 | 16) | 2048) as u32);
        return;
    }
    let box_: Bounds = cloud.bounds;
    let size: V = sub(box_.hi, box_.lo);
    let center: V = mul(add(box_.hi, box_.lo), 0.5f64);
    let mut values: [[i8; 64]; 5] = [[0; 64]; 5];
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(0isize) as *mut i8,
        size.x,
        plan(),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(1isize) as *mut i8,
        size.y,
        plan(),
    );
    format_area(
        (&raw mut values as *mut [i8; 64]).offset(2isize) as *mut i8,
        size.x * size.y,
        units(plan()),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(3isize) as *mut i8,
        cloud.low,
        plan(),
    );
    plan_length(
        (&raw mut values as *mut [i8; 64]).offset(4isize) as *mut i8,
        cloud.high,
        plan(),
    );
    let mut parts: [[u16; 96]; 5] = [[0; 96]; 5];
    let mut label: [u16; 720] = [0; 720];
    {
        let mut i: i32 = 0;
        while i < 5 {
            write_wide(&mut parts[i as usize], fixed_cstr(&values[i as usize]));
            i += 1;
        }
    }
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 720]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d elevation points, %d skipped\r\n%ls x %ls (%ls)\r\nElevation %ls to %ls"),
        points.len() as i32,
        cloud.skipped,
        (&raw mut parts as *mut [u16; 96]).offset(0isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(1isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(2isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(3isize) as *mut u16,
        (&raw mut parts as *mut [u16; 96]).offset(4isize) as *mut u16,
    );
    let mut body: tagRECT = r;
    let mut info: tagRECT = r;
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut info,
        (((1 | 16) | 2048) | 1024) as u32,
    );
    info.top = r.bottom
        - (if r.bottom - r.top < info.bottom - info.top {
            (r.bottom - r.top)
        } else {
            (info.bottom - info.top)
        });
    info.right = r.right;
    info.bottom = r.bottom;
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut info,
        ((1 | 16) | 2048) as u32,
    );
    body.bottom = info.top - 12;
    if body.bottom < body.top + 20 || r.right <= r.left + 20 {
        return;
    }
    let at0: V = v(
        ((body.left + body.right) as f64) * 0.5f64,
        ((body.top + body.bottom) as f64) * 0.5f64,
    );
    let zoom: f64 = fmin(
        ((body.right - body.left - 14) as f64) / fmax(1.0f64, size.x),
        ((body.bottom - body.top - 14) as f64) / fmax(1.0f64, size.y),
    );
    let state: i32 = SaveDC(dc);
    SelectObject(dc, GetStockObject(19));
    SelectObject(dc, GetStockObject(5));
    SetDCPenColor(dc, ui_colors().border);
    let half: V = mul(size, zoom * 0.5f64);
    if flag(draft, c"fit".as_ptr().cast_mut()) {
        Rectangle(
            dc,
            round(at0.x - half.x) as i32,
            round(at0.y - half.y) as i32,
            (round(at0.x + half.x) as i32) + 1,
            (round(at0.y + half.y) as i32) + 1,
        );
    }
    SelectObject(dc, GetStockObject(18));
    SelectObject(dc, GetStockObject(8));
    let radius: i32 = match points.len() {
        1001.. => 1,
        101.. => 2,
        _ => 3,
    };
    let middle = (cloud.low + cloud.high) * 0.5;
    for sample in points.iter().step_by(points.len().div_ceil(4096).max(1)) {
        let q: V = add(at0, mul(sub(sample.p, center), zoom));
        let x: i32 = round(q.x) as i32;
        let y: i32 = round(q.y) as i32;
        SetDCBrushColor(
            dc,
            if sample.z >= middle {
                ui_colors().accent
            } else {
                ui_colors().text
            },
        );
        Ellipse(dc, x - radius, y - radius, x + radius + 1, y + radius + 1);
    }
    RestoreDC(dc, state);
}

unsafe fn set_survey_extent(terrain: *mut Json, mut box_: Bounds) {
    if box_.hi.x - box_.lo.x <= 0.5f64 {
        box_.lo.x -= 60.0f64;
        box_.hi.x += 60.0f64;
    }
    if box_.hi.y - box_.lo.y <= 0.5f64 {
        box_.lo.y -= 60.0f64;
        box_.hi.y += 60.0f64;
    }
    let per: *mut Json = put(terrain, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
    push(per, point(box_.lo));
    push(per, point(v(box_.hi.x, box_.lo.y)));
    push(per, point(box_.hi));
    push(per, point(v(box_.lo.x, box_.hi.y)));
}

unsafe fn import_data() {
    use std::os::windows::ffi::OsStringExt;
    let Some(path) = (unsafe {
        choose_file(&[],false,"csv","Elevation data (*.csv, *.txt, *.xyz, *.tsv)\0*.csv;*.txt;*.xyz;*.tsv\0All files\0*.*\0")
    }) else {
        return;
    };
    let source = std::ffi::OsString::from_wide(path.units());
    let Some((file, info)) = std::fs::File::open(source).ok().and_then(|mut file| {
        let info = survey_guess(&mut file)?;
        Some((file, info))
    }) else {
        unsafe {
            notice(wide_ptr!("Select a text file with at least three numeric columns for east, north and elevation."))
        };
        return;
    };
    let opts: *mut Json = node(OBJECT);
    let names: *mut Json = node(ARRAY);
    let terrain: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
    let mut import = SurveyImport {
        file,
        info,
        cloud: SurveyCloud::default(),
        stamp: 0,
        existing: count(get(terrain, c"points".as_ptr().cast_mut())),
    };
    // The dialog holds this pointer while it is open, so all access uses it.
    let context: *mut SurveyImport = &raw mut import;
    let d: &mut SurveyImport = &mut *context;
    for i in 0..d.info.rows.columns {
        let index = CString::new((i + 1).to_string()).unwrap_or_default();
        let mut label = match d.info.headings.get(i) {
            Some(heading) if !heading.is_empty() => {
                let mut label = format!("{}. ", i + 1).into_bytes();
                label.extend(heading.as_bytes());
                label
            }
            _ => format!("Column {}", i + 1).into_bytes(),
        };
        label.push(0);
        setstr(
            list_row(names, label.as_mut_ptr().cast(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            index.as_ptr().cast_mut(),
        );
    }
    for (key, column) in AXES.into_iter().zip(d.info.axis) {
        let row = at(names, column.map_or(-1, |k| k as i32));
        setstr(opts, key.as_ptr().cast_mut(), id(row));
    }
    setstr(
        opts,
        c"unit".as_ptr().cast_mut(),
        if units(plan()) >= MM {
            c"m".as_ptr().cast_mut()
        } else {
            c"ft".as_ptr().cast_mut()
        },
    );
    setbool(opts, c"northUp".as_ptr().cast_mut(), true);
    setbool(
        opts,
        c"fit".as_ptr().cast_mut(),
        count(get(terrain, c"perimeter".as_ptr().cast_mut())) < 3,
    );
    setbool(opts, c"replace".as_ptr().cast_mut(), false);
    let home: Bounds = site_building_bounds(plan());
    setpt(
        opts,
        c"origin".as_ptr().cast_mut(),
        if (home.valid as i32) != 0 {
            mul(add(home.lo, home.hi), 0.5f64)
        } else {
            v(0.0f64, 0.0f64)
        },
    );
    setpt(opts, c"view".as_ptr().cast_mut(), app().center.get());
    setstr(
        opts,
        c"place".as_ptr().cast_mut(),
        if (home.valid as i32) != 0 {
            c"house".as_ptr().cast_mut()
        } else {
            c"keep".as_ptr().cast_mut()
        },
    );
    survey_update(d, opts);
    if d.cloud.distant || d.cloud.outside {
        setstr(
            opts,
            c"place".as_ptr().cast_mut(),
            c"house".as_ptr().cast_mut(),
        );
    }
    setbool(
        opts,
        c"linear".as_ptr().cast_mut(),
        d.cloud.data.len() > 300,
    );
    let mut fields: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("Easting column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Northing column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"z".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation column"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: names,
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"unit".as_ptr().cast_mut(),
            label: wide_ptr!("File units"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"ft=Feet|usft=US survey feet|in=Inches|m=Meters|mm=Millimeters"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"place".as_ptr().cast_mut(),
            label: wide_ptr!("Place points"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (home.valid as i32) != 0 {
                c"house=Center on house|keep=Keep coordinates|view=Center on current view"
                    .as_ptr()
                    .cast_mut()
            } else {
                c"house=Center on plan origin|keep=Keep coordinates|view=Center on current view"
                    .as_ptr()
                    .cast_mut()
            },
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"northUp".as_ptr().cast_mut(),
            label: wide_ptr!("North is up"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"fit".as_ptr().cast_mut(),
            label: wide_ptr!("Fit perimeter to imported points"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"replace".as_ptr().cast_mut(),
            label: wide_ptr!("Replace elevation points"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Terrain Data"),
            path: c"linear".as_ptr().cast_mut(),
            label: wide_ptr!("Use linear smoothing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut caption: [u16; 512] = [0; 512];
    let base = path
        .units()
        .rsplit(|&unit| unit == 92)
        .next()
        .unwrap_or_default();
    let title = format!("Import Terrain Data ({} columns)   ", d.info.rows.columns);
    for (unit, value) in caption
        .iter_mut()
        .zip(title.encode_utf16().chain(base.iter().copied().take(460)))
    {
        *unit = value;
    }
    let mut ui: Inspector = Inspector {
        title: &raw mut caption as *mut u16,
        target: opts,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        diagram: Some(survey_diagram),
        context: context as *mut c_void,
        ..Default::default()
    };
    'cycle3: while inspect_settings(&raw mut ui) {
        // SAFETY: the dialog has closed and no longer uses its pointer.
        let d: &mut SurveyImport = &mut *context;
        let error: *mut u16 = survey_update(d, opts);
        if !error.is_null() {
            notice(error);
            {
                continue 'cycle3;
            }
        }
        let t: *mut Json = terrain_edit();
        if flag(opts, c"replace".as_ptr().cast_mut()) {
            put(t, c"points".as_ptr().cast_mut(), node(ARRAY));
        }
        append_survey(PlanEdit::from_raw(t), &d.cloud.data);
        if flag(opts, c"linear".as_ptr().cast_mut()) {
            setstr(
                t,
                c"smoothing".as_ptr().cast_mut(),
                c"linear".as_ptr().cast_mut(),
            );
        }
        if flag(opts, c"fit".as_ptr().cast_mut()) {
            set_survey_extent(t, d.cloud.bounds);
        }
        select_one(t);
        changed(true);
        if get(plan(), c"terrain".as_ptr().cast_mut()) == t {
            fit_plan();
            swprintf(
                &raw mut caption as *mut u16,
                (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Imported %d elevation point%ls. Skipped %d row%ls."),
                d.cloud.data.len() as i32,
                if d.cloud.data.len() == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
                d.cloud.skipped,
                if d.cloud.skipped == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
            );
            notice(&raw mut caption as *mut u16);
        }
        break 'cycle3;
    }
    drop(names);
    drop(opts);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ParcelLeg {
    pub labels: [[u16; 56]; 2],
    pub page: [u16; 48],
    pub keys: [[i8; 28]; 2],
    pub bearing: [i8; 64],
    pub length: [i8; 64],
    pub delta: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Traverse {
    pub legs: *mut ParcelLeg,
    pub slots: i32,
    pub metric: bool,
    pub north: f64,
}
#[no_mangle]
pub unsafe extern "C" fn parcel_area(out: *mut i8, area: f64, u: i32) {
    if u >= MM {
        snprintf(
            out,
            64usize,
            c"%.3f ha".as_ptr().cast_mut(),
            (fabs(area) * 0.0254f64 * 0.0254f64) / 10000.0f64,
        );
    } else {
        snprintf(
            out,
            64usize,
            c"%.3f ac".as_ptr().cast_mut(),
            fabs(area) / 144.0f64 / 43560.0f64,
        );
    }
}

unsafe fn traverse_points(
    tr: *mut Traverse,
    draft: *mut Json,
    closure: *mut f64,
    error: *mut i32,
) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let mut q: V = xy(draft);
    push(out, point(q));
    (*error) = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*tr).slots {
            {
                let leg: *mut ParcelLeg = (*tr).legs.offset(i as isize);
                let az: *mut i8 = text(
                    draft,
                    (&raw mut (*leg).keys as *mut [i8; 28]).offset(0isize) as *mut i8,
                );
                let len: *mut i8 = text(
                    draft,
                    (&raw mut (*leg).keys as *mut [i8; 28]).offset(1isize) as *mut i8,
                );
                if (*az) == 0 && (*len) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut delta: V = V::default();
                if strcmp(az, &raw mut (*leg).bearing as *mut i8) == 0
                    && strcmp(len, &raw mut (*leg).length as *mut i8) == 0
                {
                    delta = (*leg).delta;
                } else {
                    let mut angle: f64 = 0.0;
                    let mut d: f64 = 0.0;
                    if !read_bearing(az, &raw mut angle)
                        || !survey_distance(len, (*tr).metric, &raw mut d)
                    {
                        (*error) = i;
                        break 'cycle1;
                    }
                    if (*(&raw mut (*leg).length as *mut i8) as i32) != 0
                        && strcmp(len, &raw mut (*leg).length as *mut i8) == 0
                    {
                        d = length((*leg).delta);
                    }
                    delta = if (*(&raw mut (*leg).bearing as *mut i8) as i32) != 0
                        && strcmp(az, &raw mut (*leg).bearing as *mut i8) == 0
                    {
                        mul(unit((*leg).delta), d)
                    } else {
                        survey_leg(angle, d, (*tr).north)
                    };
                }
                q = add(q, delta);
                if (!(fpclassify(2, 1, -1i32, -2i32, 0, (q.x + q.y) as f64) <= 0)
                    || fabs(q.x) > 10000000.0f64
                    || fabs(q.y) > 10000000.0f64
                    || length(delta) < 0.5f64)
                {
                    (*error) = i;
                    break 'cycle1;
                }
                push(out, point(q));
            }
            i += 1;
        }
    }
    (*closure) = dist(q, xy(draft));
    if ((flag(draft, c"closed".as_ptr().cast_mut()) as i32) != 0
        && count(out) > 1
        && (*closure) < 0.5f64)
    {
        remove_at(out, count(out) - 1);
    }
    return out;
}

unsafe extern "C" fn parcel_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let tr: *mut Traverse = context as *mut Traverse;
    let mut closure: f64 = 0.0;
    let mut error: i32 = 0;
    let pts: *mut Json = traverse_points(tr, draft, &raw mut closure, &raw mut error);
    let n: i32 = count(pts);
    let closed: bool = (flag(draft, c"closed".as_ptr().cast_mut()) as i32) != 0 && n >= 3;
    FillRect(dc, &raw mut r, GetSysColorBrush(5));
    SetBkMode(dc, 1);
    SetTextColor(dc, GetSysColor(8));
    let mut metrics: tagTEXTMETRICW = tagTEXTMETRICW::default();
    GetTextMetricsW(dc, &raw mut metrics);
    let line: i32 = metrics.tmHeight + 3;
    let mut summary: tagRECT = tagRECT {
        left: 4,
        top: r.bottom - 3 * line - 5,
        right: r.right - 4,
        bottom: r.bottom - 2,
    };
    let mut label: [u16; 256] = [0; 256];
    let length0: f64 = site_path_length(pts, closed);
    let scale: f64 = if ((*tr).metric as i32) != 0 {
        0.0254f64
    } else {
        (1.0f64 / 12.0f64)
    };
    let unit0: *mut u16 = if ((*tr).metric as i32) != 0 {
        wide_ptr!("m")
    } else {
        wide_ptr!("ft")
    };
    if error >= 0 {
        SetTextColor(
            dc,
            ((((167u8 as i32) | (((51u8 as u16) as i32) << 8)) as u32) | ((40u8 as u32) << 16)),
        );
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Check the bearing and distance for leg %d."),
            error + 1,
        );
    } else if n < 2 {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("Enter a bearing and distance."),
        );
    } else if closed {
        let mut area: [i8; 64] = [0; 64];
        let mut land: [i8; 64] = [0; 64];
        let mut buf: [i8; 256] = [0; 256];
        let total: f64 = fabs(polygon_signed_area(pts));
        format_area(&raw mut area as *mut i8, total, units(plan()));
        parcel_area(&raw mut land as *mut i8, total, units(plan()));
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 256]>(),
            c"Perimeter %.2f %s\n%s (%s)\n".as_ptr().cast_mut(),
            length0 * scale,
            if ((*tr).metric as i32) != 0 {
                c"m".as_ptr().cast_mut()
            } else {
                c"ft".as_ptr().cast_mut()
            },
            &raw mut area as *mut i8,
            &raw mut land as *mut i8,
        );
        write_wide(&mut label, fixed_cstr(&buf));
        let l: usize = wcslen(&raw mut label as *mut u16);
        if closure < 0.5f64 {
            wcscat(
                &raw mut label as *mut u16,
                wide_ptr!("Closes at the starting point."),
            );
        } else {
            swprintf(
                (&raw mut label as *mut u16).offset(l as isize),
                ((((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize) - l),
                wide_ptr!("Closing segment %.3f %ls"),
                closure * scale,
                unit0,
            );
        }
    } else {
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Length %.2f %ls"),
            length0 * scale,
            unit0,
        );
    }
    DrawTextW(
        dc,
        &raw mut label as *mut u16,
        -1i32,
        &raw mut summary,
        (((1 | 0) | 2048) | 16) as u32,
    );
    if n >= 2 && summary.top > 36 && r.right >= 50 {
        let mut box_: Bounds = Bounds::default();
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                include(&raw mut box_, xy(at(pts, i)));
                i += 1;
            }
        }
        let center: V = mul(add(box_.lo, box_.hi), 0.5f64);
        let span: V = sub(box_.hi, box_.lo);
        let zoom: f64 = fmin(
            ((r.right - 42) as f64) / fmax(1.0f64, span.x),
            ((summary.top - 34) as f64) / fmax(1.0f64, span.y),
        );
        let q: *mut tagPOINT = (resize(
            null_mut::<c_void>(),
            (((n as usize) + 1usize) * size_of::<tagPOINT>()),
        ) as *mut tagPOINT);
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                {
                    let at0: V = add(
                        v((r.right as f64) * 0.5f64, (summary.top as f64) * 0.5f64),
                        mul(sub(xy(at(pts, i)), center), zoom),
                    );
                    (*q.offset(i as isize)) = tagPOINT {
                        x: round(at0.x) as i32,
                        y: round(at0.y) as i32,
                    };
                }
                i += 1;
            }
        }
        (*q.offset(n as isize)) = *q.offset(0isize);
        let ink: u32 =
            ((((140u8 as i32) | (((59u8 as u16) as i32) << 8)) as u32) | ((42u8 as u32) << 16));
        let pen: *mut c_void = CreatePen(0, 2, ink);
        let dash: *mut c_void = CreatePen(1, 1, ink);
        let fill: *mut c_void = CreateSolidBrush(
            ((((246u8 as i32) | (((239u8 as u16) as i32) << 8)) as u32) | ((235u8 as u32) << 16)),
        );
        let old: *mut c_void = SelectObject(dc, GetStockObject(8));
        let brush: *mut c_void = SelectObject(dc, fill);
        if closed {
            Polygon(dc, q, n);
        }
        SelectObject(dc, pen);
        Polyline(dc, q, n);
        if closed {
            if closure >= 0.5f64 {
                SelectObject(dc, dash);
            }
            Polyline(dc, q.offset(n as isize).offset(-1isize), 2);
            SelectObject(dc, pen);
        }
        SelectObject(dc, GetSysColorBrush(5));
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let radius: i32 = if i != 0 { 3 } else { 5 };
                    Ellipse(
                        dc,
                        (*q.offset(i as isize)).x - radius,
                        (*q.offset(i as isize)).y - radius,
                        (*q.offset(i as isize)).x + radius + 1,
                        (*q.offset(i as isize)).y + radius + 1,
                    );
                }
                i += 1;
            }
        }
        SetTextColor(dc, ink);
        TextOutW(
            dc,
            (*q.offset(0isize)).x + 5,
            (*q.offset(0isize)).y - line,
            wide_ptr!("1"),
            1,
        );
        let north: V = survey_leg(0.0f64, 14.0f64, (*tr).north);
        let x: i32 = r.right - 20;
        let y: i32 = 23;
        MoveToEx(
            dc,
            x - (round(north.x) as i32),
            y - (round(north.y) as i32),
            null_mut::<tagPOINT>(),
        );
        LineTo(dc, x + (round(north.x) as i32), y + (round(north.y) as i32));
        TextOutW(
            dc,
            (x + (round(north.x) as i32)) - 4,
            (y + (round(north.y) as i32)) - line / 2,
            wide_ptr!("N"),
            1,
        );
        SelectObject(dc, old);
        SelectObject(dc, brush);
        DeleteObject(pen);
        DeleteObject(dash);
        DeleteObject(fill);
        free(q as *mut c_void);
    }
    drop(pts);
}

unsafe fn bearings(start: V, mut o: *mut Json, details: bool) {
    let draft: *mut Json = node(OBJECT);
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let metric: bool = units(plan()) >= MM;
    let north: f64 = num(settings(plan()), c"northAngle".as_ptr().cast_mut());
    let mut legs: i32 = count(pts)
        - (if (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 {
            0
        } else {
            1
        });
    if legs < 0 {
        legs = 0;
    }
    if legs > 1024 {
        drop(draft);
        notice(wide_ptr!(
            "This boundary has too many survey legs to edit as a table."
        ));
        return;
    }
    let slots: i32 = legs + 16;
    let info: *mut ParcelLeg = (resize(
        null_mut::<c_void>(),
        ((slots as usize) * size_of::<ParcelLeg>()),
    ) as *mut ParcelLeg);
    memset(
        info as *mut c_void,
        0,
        ((slots as usize) * size_of::<ParcelLeg>()),
    );
    let fields: *mut Setting = (resize(
        null_mut::<c_void>(),
        (((slots as usize) * 2usize + 6usize) * size_of::<Setting>()),
    ) as *mut Setting);
    let mut n: i32 = 0;
    setxy(draft, start);
    setbool(
        draft,
        c"closed".as_ptr().cast_mut(),
        option(o, c"closed".as_ptr().cast_mut(), true),
    );
    setstr(
        draft,
        c"label".as_ptr().cast_mut(),
        text(o, c"label".as_ptr().cast_mut()),
    );
    setbool(
        draft,
        c"showBearings".as_ptr().cast_mut(),
        option(o, c"showBearings".as_ptr().cast_mut(), true),
    );
    setnum(
        draft,
        c"setback".as_ptr().cast_mut(),
        num(o, c"setback".as_ptr().cast_mut()),
    );
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"x".as_ptr().cast_mut(),
        label: wide_ptr!("Starting X"),
        type_: DISTANCE,
        initial: start.x,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"y".as_ptr().cast_mut(),
        label: wide_ptr!("Starting Y"),
        type_: DISTANCE,
        initial: start.y,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"closed".as_ptr().cast_mut(),
        label: wide_ptr!("Close parcel"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..Default::default()
    };
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"setback".as_ptr().cast_mut(),
        label: wide_ptr!("Setback"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 2400.0f64,
        ..Default::default()
    };
    (*fields.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Parcel"),
        path: c"showBearings".as_ptr().cast_mut(),
        label: wide_ptr!("Show bearings"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    {
        let mut i: i32 = 0;
        while i < slots {
            {
                let leg: *mut ParcelLeg = info.offset(i as isize);
                let page: i32 = (i / 4) * 4;
                swprintf(
                    &raw mut (*leg).page as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Legs %d to %d"),
                    page + 1,
                    page + 4,
                );
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            snprintf(
                                (&raw mut (*leg).keys as *mut [i8; 28]).offset(j as isize)
                                    as *mut i8,
                                size_of::<[i8; 28]>(),
                                c"%s%d".as_ptr().cast_mut(),
                                if j != 0 {
                                    c"distance".as_ptr().cast_mut()
                                } else {
                                    c"bearing".as_ptr().cast_mut()
                                },
                                i,
                            );
                            swprintf(
                                (&raw mut (*leg).labels as *mut [u16; 56]).offset(j as isize)
                                    as *mut u16,
                                (((size_of::<[u16; 56]>() / size_of::<u16>()) as i32) as usize),
                                wide_ptr!("%d. %ls"),
                                i + 1,
                                if j == 0 {
                                    wide_ptr!("Bearing or azimuth")
                                } else {
                                    (if (metric as i32) != 0 {
                                        wide_ptr!("Distance (m)")
                                    } else {
                                        wide_ptr!("Distance (ft)")
                                    })
                                },
                            );
                            (*fields.offset({
                                let old = n;
                                n += 1;
                                old
                            } as isize)) = Setting {
                                page: &raw mut (*leg).page as *mut u16,
                                path: (&raw mut (*leg).keys as *mut [i8; 28]).offset(j as isize)
                                    as *mut i8,
                                label: (&raw mut (*leg).labels as *mut [u16; 56]).offset(j as isize)
                                    as *mut u16,
                                type_: LABEL,
                                ..Default::default()
                            };
                        }
                        j += 1;
                    }
                }
                if i < legs {
                    let d: V = sub(xy(at(pts, (i + 1) % count(pts))), xy(at(pts, i)));
                    (*leg).delta = d;
                    format_bearing(d, north, &raw mut (*leg).bearing as *mut i8);
                    setstr(
                        draft,
                        (&raw mut (*leg).keys as *mut [i8; 28]).offset(0isize) as *mut i8,
                        &raw mut (*leg).bearing as *mut i8,
                    );
                    snprintf(
                        &raw mut (*leg).length as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%.9g".as_ptr().cast_mut(),
                        length(d)
                            * (if (metric as i32) != 0 {
                                0.0254f64
                            } else {
                                (1.0f64 / 12.0f64)
                            }),
                    );
                    setstr(
                        draft,
                        (&raw mut (*leg).keys as *mut [i8; 28]).offset(1isize) as *mut i8,
                        &raw mut (*leg).length as *mut i8,
                    );
                }
            }
            i += 1;
        }
    }
    let mut tr: Traverse = Traverse {
        legs: info,
        slots: slots,
        metric: metric,
        north: north,
    };
    let mut ui: Inspector = Inspector {
        title: if (details as i32) != 0 {
            wide_ptr!("Property Line Specification")
        } else {
            wide_ptr!("Property Line by Bearings")
        },
        target: draft,
        fields: fields,
        count: n,
        owner: null_mut::<c_void>(),
        initial_page: if (details as i32) != 0 {
            wide_ptr!("Parcel")
        } else {
            (&raw mut (*info.offset(0isize)).page as *mut u16)
        },
        ..Default::default()
    };
    ui.diagram = Some(parcel_diagram);
    ui.context = &raw mut tr as *mut c_void;
    'cycle3: while inspect_settings(&raw mut ui) {
        let mut error: i32 = 0;
        let mut closure: f64 = 0.0;
        let out: *mut Json = traverse_points(&raw mut tr, draft, &raw mut closure, &raw mut error);
        let closed: bool = flag(draft, c"closed".as_ptr().cast_mut());
        if error >= 0 {
            let mut msg: [u16; 256] = [0; 256];
            swprintf(  &raw mut msg  as *mut u16 , (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Check leg %d. Use a bearing like N 35 20 10 E or an azimuth like 125.5, plus a positive distance."),  error + 1 );
            notice(&raw mut msg as *mut u16);
            ui.initial_page = &raw mut (*info.offset(error as isize)).page as *mut u16;
            drop(out);
            {
                continue 'cycle3;
            }
        }
        if (count(out) < (if (closed as i32) != 0 { 3 } else { 2 })) {
            notice(wide_ptr!(
                "Enter at least two legs for a closed parcel or one leg for an open boundary."
            ));
            drop(out);
            {
                continue 'cycle3;
            }
        }
        if o.is_null() {
            o = create(
                plan(),
                c"propertyLines".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
        let mut unchanged: bool = !pts.is_null() && count(out) == count(pts);
        {
            let mut i: i32 = 0;
            while ((unchanged as i32) != 0 && i < count(out)) {
                if dist(xy(at(out, i)), xy(at(pts, i))) > 1e-08f64 {
                    unchanged = false;
                }
                i += 1;
            }
        }
        if unchanged {
            drop(out);
        } else {
            put(o, c"pts".as_ptr().cast_mut(), out);
        }
        setbool(o, c"closed".as_ptr().cast_mut(), closed);
        setbool(
            o,
            c"showBearings".as_ptr().cast_mut(),
            flag(draft, c"showBearings".as_ptr().cast_mut()),
        );
        setstr(
            o,
            c"label".as_ptr().cast_mut(),
            text(draft, c"label".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"setback".as_ptr().cast_mut(),
            num(draft, c"setback".as_ptr().cast_mut()),
        );
        select_one(o);
        changed(true);
        if (closed as i32) != 0 && closure >= 0.5f64 {
            let mut msg: [u16; 180] = [0; 180];
            swprintf(
                &raw mut msg as *mut u16,
                (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!(
                    "The final point was %.2f %ls from the start. A closing segment was added."
                ),
                closure
                    * (if (metric as i32) != 0 {
                        0.0254f64
                    } else {
                        (1.0f64 / 12.0f64)
                    }),
                if (metric as i32) != 0 {
                    wide_ptr!("m")
                } else {
                    wide_ptr!("ft")
                },
            );
            notice(&raw mut msg as *mut u16);
        }
        break 'cycle3;
    }
    drop(draft);
    free(info as *mut c_void);
    free(fields as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn survey_parcel(o: *mut Json) {
    bearings(xy(at(get(o, c"pts".as_ptr().cast_mut()), 0)), o, true);
}

#[no_mangle]
pub unsafe extern "C" fn survey_click(p: V) -> bool {
    if app().variant.get() != SITE_BEARINGS {
        return false;
    }
    set_tool(SELECT_TOOL);
    bearings(
        snap_position(p, false, false, false, false),
        null_mut::<Json>(),
        false,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn survey_command(cmd: i32) -> bool {
    if cmd == SITE_IMPORT {
        show_site();
        import_data();
        return true;
    }
    if cmd != SITE_BEARINGS {
        return false;
    }
    show_site();
    if strcmp(
        entity_group(plan(), app().sel.get()),
        c"propertyLines".as_ptr().cast_mut(),
    ) == 0
    {
        bearings(
            xy(at(get(app().sel.get(), c"pts".as_ptr().cast_mut()), 0)),
            app().sel.get(),
            false,
        );
    } else {
        begin_variant(SITE_POINT, SITE_BEARINGS, None);
    }
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn bearing(text: &str) -> Option<f64> {
        parse_bearing(&text.as_bytes().to_ascii_uppercase())
    }

    fn row(values: &[f64]) -> Row {
        let mut row = [f64::NAN; SURVEY_COLUMNS];
        row[..values.len()].copy_from_slice(values);
        row
    }

    fn split(line: &[u8], delimiter: u8) -> Vec<&[u8]> {
        let mut cells: [&[u8]; SURVEY_COLUMNS] = [&[]; SURVEY_COLUMNS];
        let n = columns(line, delimiter, &mut cells);
        cells[..n].to_vec()
    }

    fn key(s: &CStr) -> *mut i8 {
        s.as_ptr().cast_mut()
    }

    /// Exercise desktop file reading and the borrowed CRT entry point on one file.
    struct File {
        path: std::path::PathBuf,
        stream: *mut c_void,
    }

    impl File {
        fn new(name: &str, contents: &[u8]) -> Self {
            use std::os::windows::ffi::OsStrExt;
            let name = format!("architect-survey-{}-{name}.csv", std::process::id());
            let path = std::env::temp_dir().join(name);
            std::fs::write(&path, contents).unwrap();
            let mut wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let stream = unsafe { _wfopen(wide.as_mut_ptr(), wide_ptr!("rb")) };
            assert!(!stream.is_null());
            Self { path, stream }
        }

        fn layout(&self) -> SurveyFile {
            survey_guess(&mut std::fs::File::open(&self.path).unwrap()).unwrap()
        }

        fn scan(&self, options: PlanRef<'_>) -> (SurveyCloud, Result<(), SurveyError>) {
            let mut file = std::fs::File::open(&self.path).unwrap();
            let info = survey_guess(&mut file).unwrap();
            let mut cloud = SurveyCloud::default();
            let result = scan_cloud(
                &mut file,
                &info,
                SurveyChoices::read(options, &info),
                &mut cloud,
                PlanEdit::missing(),
            );
            (cloud, result)
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            unsafe { fclose(self.stream) };
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn read_angles_with_and_without_units() {
        assert_eq!(dms(b"35.5"), Some(35.5));
        assert_eq!(dms(b"30 15 36"), dms(b"30D15'36\""));
        assert!(close(dms(b"30DEG 15MIN 36SEC").unwrap(), 30.26));
        let marks = "30\u{b0}15\u{2032}36\u{2033}";
        assert!(close(dms(marks.as_bytes()).unwrap(), 30.26));
        assert!(close(dms(b"30-15-36''").unwrap(), 30.26));
        assert_eq!(dms(b"15'"), Some(0.25));
        for bad in [
            &b""[..],
            b".",
            b"30 60",
            b"30-",
            b"30'15D",
            b"1 2 3 4",
            b"-5",
            b"5X",
            b"1E999",
        ] {
            assert_eq!(dms(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn angle_entry_points_keep_their_result_rules() {
        let read = |s: &CStr| {
            let mut x = 7.0;
            let ok = unsafe { read_angle_degrees(key(s), &raw mut x) };
            (ok, x)
        };
        assert_eq!(read(c" - 12d 30m "), (true, -12.5));
        assert_eq!(read(c"+90"), (true, 90.0));
        assert_eq!(read(c"1-2"), (false, 7.0));
        assert_eq!(read(c"abc"), (false, 7.0));
        assert_eq!(read(c"  "), (false, 0.0));
        assert_eq!(read(c"20000000"), (false, 20000000.0));
        let long = CString::new(" ".repeat(ANGLE_CAPACITY - 1) + "1").unwrap();
        assert_eq!(read(&long), (false, 7.0));
        unsafe {
            assert!(!read_angle_degrees(null_mut(), null_mut()));
            assert!(!read_bearing(null_mut(), null_mut()));
        }
    }

    #[test]
    fn read_bearings_and_azimuths() {
        for (text, expected) in [
            ("n", 0.0),
            (" West ", 270.0),
            ("NE", 0.0),
            ("S W", 180.0),
            ("N 45 E", 45.0),
            ("N45W", 315.0),
            ("s 30d30' e", 149.5),
            ("S 10 W", 190.0),
            ("az 125.5", 125.5),
            ("Azimuth: 90", 90.0),
            ("360", 0.0),
        ] {
            let found = bearing(text).unwrap();
            assert!(close(found, expected), "{text}: {found}");
        }
        for bad in ["az.= 1", "N 91 E", "361", "", "N 10"] {
            assert_eq!(bearing(bad), None, "{bad}");
        }
    }

    #[test]
    fn format_angles() {
        assert_eq!(dms_text(12.5), "12\u{b0}30'");
        assert_eq!(dms_text(-1.0 - 1.0 / 3600.0), "-1\u{b0}0'1\"");
        assert_eq!(dms_text(-0.00001), "0\u{b0}");
        assert_eq!(dms_text(59.99999999), "60\u{b0}");
        assert_eq!(dms_text(f64::NAN), "?");
        assert_eq!(dms_text(1e8), "?");
        let mut out = [1i8; TEXT_CAPACITY];
        unsafe { format_dms(out.as_mut_ptr(), 3.0) };
        let text = unsafe { CStr::from_ptr(out.as_ptr()) };
        assert_eq!(text.to_bytes(), "3\u{b0}".as_bytes());
    }

    #[test]
    fn bearings_survive_a_round_trip() {
        assert_eq!(bearing_text(v(0.0, -1.0), 0.0), "N 0\u{b0}00'00\" E");
        assert_eq!(bearing_text(v(-1.0, 1.0), 0.0), "S 45\u{b0}00'00\" W");
        for north in [0.0, 17.25, -40.0] {
            for step in 0..720 {
                let angle = step as f64 * 0.5;
                let text = bearing_text(survey_leg(angle, 100.0, north), north);
                let found = bearing(&text).unwrap();
                let error = (found - angle).abs();
                assert!(error.min(360.0 - error) < 1e-6, "{angle} {text} {found}");
            }
        }
    }

    #[test]
    fn split_cells_and_find_delimiters() {
        assert_eq!(survey_delimiter(b"1,2,3"), b',');
        assert_eq!(survey_delimiter(b"1\t2,5\t3"), b'\t');
        assert_eq!(survey_delimiter(b"1,5;2,5;3"), b',');
        assert_eq!(survey_delimiter(b"1;2;3,5"), b';');
        assert_eq!(survey_delimiter(b"\"a,b\" 2 3"), b' ');
        assert_eq!(split(b"\"a,b\", 2 ,,", b','), [&b"a,b"[..], b"2", b"", b""]);
        assert_eq!(split(b"1 \t 2   3", b' '), [b"1", b"2", b"3"]);
        assert_eq!(split(b"\"", b','), [b"\""]);
        assert_eq!(split(&[b','; 200], b',').len(), SURVEY_COLUMNS);
    }

    #[test]
    fn only_plain_finite_numbers_are_coordinates() {
        for (cell, x) in [
            (&b" 12.5 "[..], 12.5),
            (b"1.", 1.0),
            (b".5", 0.5),
            (b"+1e3", 1000.0),
            (b"-2E-1", -0.2),
        ] {
            assert_eq!(survey_number(cell), Some(x));
        }
        for bad in [
            &b""[..],
            b" ",
            b".",
            b"-",
            b"1e",
            b"1 2",
            b"0x10",
            b"inf",
            b"nan",
            b"1e999",
            b"5ft",
            b"\xff",
        ] {
            assert_eq!(survey_number(bad), None);
        }
    }

    #[test]
    fn choose_axes_from_headings_or_samples() {
        assert_eq!(header_axis(b"Easting (ft)"), None);
        assert_eq!(header_axis(b"EAST-ing"), Some(0));
        assert_eq!(header_axis(b"Lat."), Some(1));
        assert_eq!(header_axis(b"Elev"), Some(2));
        let nan = f64::NAN;
        let pnez = [
            row(&[1.0, 500.5, 600.5, 10.0]),
            row(&[2.0, 501.5, 601.5, 11.0]),
        ];
        assert_eq!(guess_axes(&pnez, 4), [2, 1, 3]);
        assert_eq!(guess_axes(&[row(&[1.5, 2.0, 3.0, 4.0])], 4), [0, 1, 2]);
        assert_eq!(guess_axes(&[row(&[nan, 2.0, 3.0, 4.0])], 4), [1, 2, 3]);
        assert_eq!(guess_axes(&[row(&[1.0, nan, 3.0, 4.0])], 4), [0, 2, 3]);
        assert_eq!(guess_axes(&[row(&[nan, 5.0])], 2), [1, 1, 2]);
    }

    #[test]
    fn transform_units_and_north() {
        let mut t = SurveyTransform {
            axis: [1, 0, 2],
            scale: 12.0,
            north_up: true,
        };
        let sample = row(&[2.0, 1.0, 3.0]);
        let point = t.apply(&sample).unwrap();
        assert_eq!((point.p.x, point.p.y, point.z), (12.0, -24.0, 36.0));
        t.north_up = false;
        assert_eq!(t.apply(&sample).unwrap().p.y, 24.0);
        assert!(t.apply(&row(&[2.0, 1.0])).is_none());
        assert!(t.apply(&row(&[2.0, 1.0, 1e7])).is_none());
        assert!(t.apply(&row(&[2.0, 1e12, 1.0])).is_none());
    }

    #[test]
    fn center_round_and_limit_points() {
        let t = SurveyTransform {
            axis: [0, 1, 2],
            scale: 1.0,
            north_up: false,
        };
        let mut cloud = SurveyCloud::default();
        assert_eq!(cloud.place(None), Err(SurveyError::Empty));
        for p in [[5e8, 5e8, 1.234], [5e8 + 10.0, 5e8 + 20.0, -4.0]] {
            cloud.add_row(&row(&p), &t).unwrap();
        }
        cloud.add_row(&row(&[1.0]), &t).unwrap();
        assert!(cloud.distant);
        assert_eq!((cloud.data.len(), cloud.skipped), (2, 1));
        cloud.place(Some(v(100.0, 200.0))).unwrap();
        assert_eq!((cloud.data[0].p.x, cloud.data[0].p.y), (95.0, 190.0));
        assert_eq!((cloud.bounds.hi.x, cloud.bounds.hi.y), (105.0, 210.0));
        assert_eq!((cloud.low, cloud.high), (-4.0, 1.23));

        let mut full = SurveyCloud::default();
        let sample = row(&[2e7, 0.0, 0.0]);
        for _ in 0..SURVEY_LIMIT {
            full.add_row(&sample, &t).unwrap();
        }
        assert_eq!(full.add_row(&sample, &t), Err(SurveyError::Limit));
        assert_eq!(full.data.len(), SURVEY_LIMIT);
        assert_eq!(full.place(None), Err(SurveyError::Outside));
    }

    #[test]
    fn import_a_file_with_headings_comments_and_bad_rows() {
        let mut text = b"\xef\xbb\xbfName,Northing,Easting,Elev\r\n# note\r\n\r\n".to_vec();
        text.extend(b"a,2,1,3\r\nb,oops,1,3\r\n");
        text.extend(vec![b'9'; SURVEY_LINE + 50]);
        text.extend(b"\nc,20,10,30");
        let file = File::new("headings", &text);
        let info = file.layout();
        assert_eq!(info.axis, [Some(2), Some(1), Some(3)]);
        assert_eq!(info.rows.columns, 4);
        assert_eq!(info.headings[1].as_c_str(), c"Northing");
        let (cloud, result) = file.scan(PlanRef::empty());
        assert_eq!(result, Ok(()));
        assert_eq!((cloud.data.len(), cloud.skipped), (2, 2));
        assert_eq!((cloud.data[1].p.x, cloud.data[1].p.y), (120.0, -240.0));
        assert_eq!((cloud.low, cloud.high), (36.0, 360.0));
    }

    #[test]
    fn import_choices_select_columns_and_units() {
        let file = File::new("choices", b"1 2 3\n4 5 6\n");
        unsafe {
            let options = node(OBJECT);
            setstr(options, key(c"x"), key(c"3"));
            setnum(options, key(c"z"), 1.0);
            setstr(options, key(c"unit"), key(c"in"));
            setstr(options, key(c"place"), key(c"keep"));
            let (cloud, result) = file.scan(PlanRef::from_raw(options));
            assert_eq!(result, Ok(()));
            let first = cloud.data[0];
            assert_eq!((first.p.x, first.p.y, first.z), (3.0, -2.0, 1.0));
            setstr(options, key(c"x"), key(c"2"));
            assert_eq!(
                file.scan(PlanRef::from_raw(options)).1,
                Err(SurveyError::SharedColumn)
            );
            setstr(options, key(c"x"), key(c"4"));
            assert_eq!(
                file.scan(PlanRef::from_raw(options)).1,
                Err(SurveyError::Column)
            );
            setstr(options, key(c"x"), key(c""));
            assert_eq!(
                file.scan(PlanRef::from_raw(options)).1,
                Err(SurveyError::Column)
            );
            drop(options);
        }
    }

    #[test]
    fn native_entry_point_returns_points_and_a_summary() {
        let file = File::new("native", b"1,2,3\nbad\n4,5,6\n");
        unsafe {
            let summary = node(OBJECT);
            let points = survey_points(file.stream, null_mut(), summary);
            assert_eq!(count(points), 2);
            assert_eq!(num(at(points, 1), key(c"z")), 72.0);
            assert_eq!(num(summary, key(c"x")), 1.0);
            assert_eq!(num(summary, key(c"skipped")), 1.0);
            assert_eq!(num(summary, key(c"columns")), 3.0);
            drop(points);
            assert!(survey_points(null_mut(), null_mut(), summary).is_null());
            assert_eq!(count(summary), 0);
            drop(summary);
        }
    }
}
