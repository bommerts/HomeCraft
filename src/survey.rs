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

pub(crate) fn dms_text(angle: f64) -> String {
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

pub(crate) fn bearing_text(d: V, north: f64) -> String {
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

fn survey_inches(text: &[u8], metric: bool) -> Option<f64> {
    let bare = text
        .iter()
        .all(|&b| b.is_ascii_digit() || is_space(b) || matches!(b, b'.' | b','));
    let inches = length_inches(text, if metric { METERS } else { INCHES })?;
    // A bare imperial survey distance is in feet. Preserve the parser's
    // original output on inputs already beyond its range.
    Some(if !metric && bare && inches.abs() < 1e7 {
        inches * 12.
    } else {
        inches
    })
}

fn valid_leg_length(d: f64) -> bool {
    d > 0. && d < 1e7
}

/// # Safety
/// Input must be terminated or null and a non-null output writable.
#[no_mangle]
pub unsafe extern "C" fn survey_distance(s: *mut i8, metric: bool, out: *mut f64) -> bool {
    if s.is_null() || out.is_null() {
        return false;
    }
    let Some(inches) = survey_inches(unsafe { CStr::from_ptr(s) }.to_bytes(), metric) else {
        return false;
    };
    unsafe { out.write(inches) };
    valid_leg_length(inches)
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
    fn message(self) -> &'static [u16] {
        match self {
            Self::Reread => wide_str!("Cannot reread this survey file."),
            Self::Column => wide_str!("Choose a valid column for each coordinate."),
            Self::SharedColumn => {
                wide_str!("Choose separate columns for easting, northing and elevation.")
            }
            Self::Limit => {
                wide_str!("More than 50,000 elevation points. Choose a smaller survey.")
            }
            Self::Read => wide_str!("Unable to read the survey file."),
            Self::Empty => wide_str!("No complete rows with these columns."),
            Self::Outside => {
                wide_str!("Survey coordinates are outside the plan. Choose a centered placement.")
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
    cloud: std::rc::Rc<SurveyCloud>,
    stamp: Option<u64>,
    existing: usize,
}

type SurveyDialog = std::cell::RefCell<SurveyImport>;

impl SurveyImport {
    fn open(path: &DrawingPath, existing: usize) -> Option<Self> {
        use std::os::windows::ffi::OsStringExt;
        let mut file = std::fs::File::open(std::ffi::OsString::from_wide(path.units())).ok()?;
        let info = survey_guess(&mut file)?;
        Some(Self {
            file,
            info,
            cloud: std::rc::Rc::default(),
            stamp: None,
            existing,
        })
    }

    fn update(&mut self, options: PlanRef<'_>) -> Result<std::rc::Rc<SurveyCloud>, &'static [u16]> {
        let keys = [
            c"x", c"y", c"z", c"unit", c"place", c"northUp", c"origin", c"view",
        ];
        let stamp = keys
            .into_iter()
            .fold(0, |stamp, key| options.field(key).stamp(stamp));
        if self.stamp != Some(stamp) {
            let mut cloud = SurveyCloud::default();
            let choices = SurveyChoices::read(options, &self.info);
            cloud.error = scan_cloud(
                &mut self.file,
                &self.info,
                choices,
                &mut cloud,
                PlanEdit::missing(),
            )
            .err();
            self.cloud = std::rc::Rc::new(cloud);
            self.stamp = Some(stamp);
        }
        if let Some(error) = self.cloud.error {
            return Err(error.message());
        }
        if !options.flag(c"replace")
            && self.existing.saturating_add(self.cloud.data.len()) > SURVEY_LIMIT
        {
            return Err(wide_str!("More than 50,000 points in total. Choose Replace elevation points or use a smaller survey."));
        }
        Ok(self.cloud.clone())
    }

    fn settings(&mut self, drawing: PlanRef<'_>, home: Bounds, view: V) -> json::Owned {
        let mut options = json::Owned::empty_object();
        let mut draft = options.edit();
        for (key, column) in AXES.into_iter().zip(self.info.axis) {
            let id = column
                .map(|i| CString::new((i + 1).to_string()).unwrap_or_default())
                .unwrap_or_default();
            draft.set_text(key, &id);
        }
        draft.set_text(
            c"unit",
            if plan_units(drawing) >= MM {
                c"m"
            } else {
                c"ft"
            },
        );
        draft.set_flag(c"northUp", true);
        draft.set_flag(
            c"fit",
            drawing.field(c"terrain").field(c"perimeter").count() < 3,
        );
        draft.set_flag(c"replace", false);
        draft.set_point(
            c"origin",
            if home.valid {
                mul(add(home.lo, home.hi), 0.5)
            } else {
                v(0., 0.)
            },
        );
        draft.set_point(c"view", view);
        draft.set_text(c"place", if home.valid { c"house" } else { c"keep" });
        // Distant coordinates may be invalid until the first centering pass.
        let _ = self.update(draft.view());
        if self.cloud.distant || self.cloud.outside {
            draft.set_text(c"place", c"house");
        }
        draft.set_flag(c"linear", self.cloud.data.len() > 300);
        options
    }

    fn title(&self, path: &DrawingPath) -> Vec<u16> {
        let name = path
            .units()
            .rsplit(|&ch| ch == 92)
            .next()
            .unwrap_or_default();
        format!(
            "Import Terrain Data ({} columns)   ",
            self.info.rows.columns
        )
        .encode_utf16()
        .chain(name.iter().copied().take(460))
        .collect()
    }

    fn fields(&self, home: bool) -> InspectorFields {
        let mut names = json::Owned::empty_array();
        for i in 0..self.info.rows.columns {
            let id = CString::new((i + 1).to_string()).unwrap_or_default();
            let label = if let Some(heading) = self.info.headings.get(i).filter(|h| !h.is_empty()) {
                let mut label = format!("{}. ", i + 1).into_bytes();
                label.extend(heading.as_bytes());
                label
            } else {
                format!("Column {}", i + 1).into_bytes()
            };
            names
                .edit()
                .append_owned(named_choice(&id, &CString::new(label).unwrap_or_default()));
        }
        let columns = InspectorChoices::new(names);
        let page = wide_str!("Terrain Data");
        let mut fields = InspectorFields::default();
        fields
            .add(page, c"x", wide_str!("Easting column"), CHOICE)
            .shared_items(&columns);
        fields
            .add(page, c"y", wide_str!("Northing column"), CHOICE)
            .shared_items(&columns);
        fields
            .add(page, c"z", wide_str!("Elevation column"), CHOICE)
            .shared_items(&columns);
        fields
            .add(page, c"unit", wide_str!("File units"), CHOICE)
            .options(c"ft=Feet|usft=US survey feet|in=Inches|m=Meters|mm=Millimeters");
        fields
            .add(page, c"place", wide_str!("Place points"), CHOICE)
            .options(if home {
                c"house=Center on house|keep=Keep coordinates|view=Center on current view"
            } else {
                c"house=Center on plan origin|keep=Keep coordinates|view=Center on current view"
            });
        fields
            .add(page, c"northUp", wide_str!("North is up"), CHECK_BOX)
            .initial(1.);
        fields.add(
            page,
            c"fit",
            wide_str!("Fit perimeter to imported points"),
            CHECK_BOX,
        );
        fields.add(
            page,
            c"replace",
            wide_str!("Replace elevation points"),
            CHECK_BOX,
        );
        fields.add(
            page,
            c"linear",
            wide_str!("Use linear smoothing"),
            CHECK_BOX,
        );
        fields
    }
}

impl SurveyCloud {
    fn label(&self, drawing: PlanRef<'_>) -> Vec<u16> {
        let size = sub(self.bounds.hi, self.bounds.lo);
        let length = |n| plan_length_text(drawing, n);
        format!(
            "{} elevation points, {} skipped\r\n{} x {} ({})\r\nElevation {} to {}",
            self.data.len(),
            self.skipped,
            length(size.x),
            length(size.y),
            area_text(size.x * size.y, plan_units(drawing) >= MM),
            length(self.low),
            length(self.high)
        )
        .encode_utf16()
        .collect()
    }

    fn plot(&self, canvas: &mut SavedDc, body: tagRECT, fit: bool) {
        let Some((w, h)) = body.positive_extent() else {
            return;
        };
        if w <= 20 || h < 20 {
            return;
        }
        let colors = ui_colors();
        let size = sub(self.bounds.hi, self.bounds.lo);
        let center = mul(add(self.bounds.hi, self.bounds.lo), 0.5);
        let at = v(
            f64::from(body.left) + f64::from(w) * 0.5,
            f64::from(body.top) + f64::from(h) * 0.5,
        );
        let zoom = (f64::from(w - 14) / size.x.max(1.)).min(f64::from(h - 14) / size.y.max(1.));
        if fit {
            let half = mul(size, zoom * 0.5);
            canvas.frame(
                tagRECT {
                    left: round(at.x - half.x) as i32,
                    top: round(at.y - half.y) as i32,
                    right: (round(at.x + half.x) as i32).saturating_add(1),
                    bottom: (round(at.y + half.y) as i32).saturating_add(1),
                },
                colors.border,
            );
        }
        let radius = match self.data.len() {
            1001.. => 1,
            101.. => 2,
            _ => 3,
        };
        let middle = (self.low + self.high) * 0.5;
        let step = self.data.len().div_ceil(4096).max(1);
        canvas.dots(self.data.iter().step_by(step).map(|sample| {
            let q = add(at, mul(sub(sample.p, center), zoom));
            let x = round(q.x) as i32;
            let y = round(q.y) as i32;
            let bounds = tagRECT {
                left: x.saturating_sub(radius),
                top: y.saturating_sub(radius),
                right: x.saturating_add(radius + 1),
                bottom: y.saturating_add(radius + 1),
            };
            (
                bounds,
                if sample.z >= middle {
                    colors.accent
                } else {
                    colors.text
                },
            )
        }));
    }

    fn apply(&self, mut drawing: PlanEdit<'_>, site: PlanRef<'_>, options: PlanRef<'_>) -> bool {
        let replace = options.flag(c"replace");
        let points = drawing.view().field(c"terrain").field(c"points");
        if self.data.is_empty()
            || self.error.is_some()
            || self.data.len() > SURVEY_LIMIT
            || !replace
                && (!matches!(points.kind(), ARRAY | NIL)
                    || points.count() as usize > SURVEY_LIMIT - self.data.len())
        {
            return false;
        }
        prepare_terrain(&mut drawing, site);
        let mut terrain = drawing.field(c"terrain");
        if replace {
            terrain.replace(c"points", json::Owned::empty_array());
        }
        append_survey(terrain.reborrow(), &self.data);
        if options.flag(c"linear") {
            terrain.set_text(c"smoothing", c"linear");
        }
        if options.flag(c"fit") {
            let mut b = self.bounds;
            if b.hi.x - b.lo.x <= 0.5 {
                b.lo.x -= 60.;
                b.hi.x += 60.;
            }
            if b.hi.y - b.lo.y <= 0.5 {
                b.lo.y -= 60.;
                b.hi.y += 60.;
            }
            terrain.replace(c"perimeter", box_ring(b));
        }
        true
    }

    fn summary(&self) -> Vec<u16> {
        format!(
            "Imported {} elevation point{}. Skipped {} row{}.",
            self.data.len(),
            if self.data.len() == 1 { "" } else { "s" },
            self.skipped,
            if self.skipped == 1 { "" } else { "s" }
        )
        .encode_utf16()
        .chain([0])
        .collect()
    }
}

/// Retain the point set independently of the dialog while GDI paints it.
/// A nested paint can rescan the file without invalidating these samples.
unsafe extern "C" fn survey_diagram(
    dc: *mut c_void,
    rect: tagRECT,
    draft: *mut Json,
    token: *mut c_void,
) {
    let Some(dialog) = InspectorContext::<SurveyDialog>::lookup(token) else {
        return;
    };
    let options = unsafe { PlanRef::from_raw(draft) };
    let fit = options.flag(c"fit");
    let result = {
        let Ok(mut state) = dialog.try_borrow_mut() else {
            return;
        };
        state.update(options)
    };
    let Some(mut canvas) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    let colors = ui_colors();
    canvas.fill(rect, colors.field);
    let mut body = tagRECT {
        left: rect.left.saturating_add(8),
        right: rect.right.saturating_sub(8),
        top: rect.top.saturating_add(8),
        bottom: rect.bottom.saturating_sub(8),
    };
    match result {
        Err(message) => {
            canvas.diagram_caption(body, colors.text, message, false);
        }
        Ok(cloud) => {
            let label = cloud.label(unsafe { PlanRef::from_raw(plan()) });
            if let Some(top) = canvas.diagram_caption(body, colors.text, &label, true) {
                body.bottom = top.saturating_sub(12);
                cloud.plot(&mut canvas, body, fit);
            }
        }
    }
}

unsafe fn import_data() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let generation = tool_generation();
    let Some(path) = (unsafe {
        choose_file(&[],false,"csv",
        "Elevation data (*.csv, *.txt, *.xyz, *.tsv)\0*.csv;*.txt;*.xyz;*.tsv\0All files\0*.*\0")
    }) else {
        return;
    };
    if generation != tool_generation() || !unsafe { mark.current() } {
        return;
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let existing = drawing.field(c"terrain").field(c"points").count() as usize;
    let Some(mut import) = SurveyImport::open(&path, existing) else {
        unsafe {
            notice(wide_ptr!("Select a text file with at least three numeric columns for east, north and elevation."))
        };
        return;
    };
    let home = site_home_bounds(library, drawing);
    let mut draft = import.settings(drawing, home, app().center.get());
    let mut fields = import.fields(home.valid);
    let title = import.title(&path);
    let dialog = std::rc::Rc::new(SurveyDialog::new(import));
    let Some(callback) = InspectorContext::register(dialog.clone()) else {
        return;
    };
    let cloud = loop {
        let options = Inspector {
            context: callback.token(),
            diagram: Some(survey_diagram),
            ..Default::default()
        };
        if !unsafe { fields.edit_using(&title, &mut draft, options) }
            || generation != tool_generation()
            || !unsafe { mark.current() }
        {
            return;
        }
        let result = {
            let Ok(mut state) = dialog.try_borrow_mut() else {
                return;
            };
            state.update(draft.view())
        };
        match result {
            Ok(cloud) => break cloud,
            Err(message) => {
                let mut text: Vec<u16> = wide_content(message).iter().copied().chain([0]).collect();
                unsafe { notice(text.as_mut_ptr()) };
                if generation != tool_generation() || !unsafe { mark.current() } {
                    return;
                }
            }
        }
    };
    // No dialog or file is needed while committing and fitting the view.
    std::mem::drop(callback);
    std::mem::drop(dialog);
    let Some(target) = DrawingMark::capture() else {
        return;
    };
    let (site, mut drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data).field(c"site"),
            PlanEdit::from_raw(plan()),
        )
    };
    if !cloud.apply(drawing.reborrow(), site, draft.view()) {
        return;
    }
    let terrain = drawing.field(c"terrain").as_mut_ptr();
    unsafe {
        select_one(terrain);
        changed(true);
    }
    if target.same_drawing()
        && unsafe { PlanRef::from_raw(plan()) }
            .field(c"terrain")
            .as_ptr()
            == terrain
    {
        unsafe { fit_plan() };
        if target.same_drawing() {
            unsafe { notice(cloud.summary().as_mut_ptr()) };
        }
    }
}

pub(crate) fn parcel_area_text(area: f64, metric: bool) -> String {
    if metric {
        format!("{:.3} ha", area.abs() * 0.0254 * 0.0254 / 10000.)
    } else {
        format!("{:.3} ac", area.abs() / 144. / 43560.)
    }
}

/// # Safety
/// The output buffer must hold at least 64 bytes.
#[no_mangle]
pub unsafe extern "C" fn parcel_area(out: *mut i8, area: f64, u: i32) {
    if !out.is_null() {
        unsafe { write_text(out, &parcel_area_text(area, u >= MM)) };
    }
}

pub(crate) fn parcel_units(metric: bool) -> (f64, &'static str) {
    if metric {
        (0.0254, "m")
    } else {
        (1. / 12., "ft")
    }
}

struct ParcelLeg {
    bearing_key: CString,
    distance_key: CString,
    bearing: CString,
    distance: CString,
    delta: V,
}

impl ParcelLeg {
    fn new(index: usize, delta: Option<V>, north: f64, metric: bool) -> Self {
        let bearing = delta.map(|d| bearing_text(d, north)).unwrap_or_default();
        let distance = delta
            .map(|d| significant_text(length(d) * parcel_units(metric).0, 9))
            .unwrap_or_default();
        Self {
            bearing_key: CString::new(format!("bearing{index}")).unwrap_or_default(),
            distance_key: CString::new(format!("distance{index}")).unwrap_or_default(),
            bearing: CString::new(bearing).unwrap_or_default(),
            distance: CString::new(distance).unwrap_or_default(),
            delta: delta.unwrap_or_default(),
        }
    }

    /// A label-only edit must not round the path to the displayed
    /// bearing or distance. Preserve each unchanged component separately.
    fn displacement(&self, draft: PlanRef<'_>, metric: bool, north: f64) -> Result<Option<V>, ()> {
        let az = draft.text(&self.bearing_key);
        let len = draft.text(&self.distance_key);
        if az.is_empty() && len.is_empty() {
            return Ok(None);
        }
        let same_angle = az == self.bearing.as_c_str();
        let same_distance = len == self.distance.as_c_str();
        if same_angle && same_distance {
            return Ok(Some(self.delta));
        }
        if az.to_bytes().len() >= ANGLE_CAPACITY {
            return Err(());
        }
        let angle = parse_bearing(&az.to_bytes().to_ascii_uppercase()).ok_or(())?;
        let mut d = survey_inches(len.to_bytes(), metric)
            .filter(|&d| valid_leg_length(d))
            .ok_or(())?;
        if same_distance && !len.is_empty() {
            d = length(self.delta);
        }
        Ok(Some(if same_angle && !az.is_empty() {
            mul(unit(self.delta), d)
        } else {
            survey_leg(angle, d, north)
        }))
    }
}

struct Traverse {
    legs: Vec<ParcelLeg>,
    metric: bool,
    north: f64,
}

struct Boundary {
    points: Vec<V>,
    closure: f64,
    error: Option<usize>,
}

fn parcel_page(index: usize) -> Vec<u16> {
    let group = index / 4 * 4;
    format!("Legs {} to {}", group + 1, group + 4)
        .encode_utf16()
        .chain([0])
        .collect()
}

impl Traverse {
    fn prepare(
        drawing: PlanRef<'_>,
        source: PlanRef<'_>,
        start: V,
    ) -> Option<(Self, json::Owned, InspectorFields)> {
        let points = source.field(c"pts");
        let n = (points.count() as usize).saturating_sub(usize::from(!source.flag(c"closed")));
        if n > 1024 {
            return None;
        }
        let metric = plan_units(drawing) >= MM;
        let north = drawing.settings().num(c"northAngle");
        let mut draft = json::Owned::empty_object();
        let mut target = draft.edit();
        target.set_xy(start);
        target.set_flag(c"closed", source.option(c"closed", true));
        target.set_text(c"label", source.text(c"label"));
        target.set_flag(c"showBearings", source.option(c"showBearings", true));
        target.set_number(c"setback", source.num(c"setback"));
        let mut fields = InspectorFields::default();
        let page = wide_str!("Parcel");
        fields
            .add(page, c"x", wide_str!("Starting X"), DISTANCE)
            .range(start.x, -1e7, 1e7);
        fields
            .add(page, c"y", wide_str!("Starting Y"), DISTANCE)
            .range(start.y, -1e7, 1e7);
        fields
            .add(page, c"closed", wide_str!("Close parcel"), CHECK_BOX)
            .initial(1.);
        fields.add(page, c"label", wide_str!("Label"), LABEL);
        fields
            .add(page, c"setback", wide_str!("Setback"), DISTANCE)
            .range(0., 0., 2400.);
        fields
            .add(page, c"showBearings", wide_str!("Show bearings"), CHECK_BOX)
            .initial(1.);
        let mut legs = Vec::with_capacity(n + 16);
        for i in 0..n + 16 {
            let delta = (i < n).then(|| {
                sub(
                    points.at((i as i32 + 1) % points.count()).xy(),
                    points.at(i as i32).xy(),
                )
            });
            let leg = ParcelLeg::new(i, delta, north, metric);
            let page = parcel_page(i);
            let bearing: Vec<_> = format!("{}. Bearing or azimuth", i + 1)
                .encode_utf16()
                .collect();
            let distance: Vec<_> = format!("{}. Distance ({})", i + 1, parcel_units(metric).1)
                .encode_utf16()
                .collect();
            fields.add(&page, &leg.bearing_key, &bearing, LABEL);
            fields.add(&page, &leg.distance_key, &distance, LABEL);
            if delta.is_some() {
                target.set_text(&leg.bearing_key, &leg.bearing);
                target.set_text(&leg.distance_key, &leg.distance);
            }
            legs.push(leg);
        }
        Some((
            Self {
                legs,
                metric,
                north,
            },
            draft,
            fields,
        ))
    }

    fn trace(&self, draft: PlanRef<'_>) -> Boundary {
        let start = draft.xy();
        let mut q = start;
        let mut points = vec![start];
        let mut error = None;
        for (i, leg) in self.legs.iter().enumerate() {
            let delta = match leg.displacement(draft, self.metric, self.north) {
                Ok(None) => continue,
                Ok(Some(delta)) => delta,
                Err(()) => {
                    error = Some(i);
                    break;
                }
            };
            q = add(q, delta);
            if !(q.x + q.y).is_finite() || q.x.abs() > 1e7 || q.y.abs() > 1e7 || length(delta) < 0.5
            {
                error = Some(i);
                break;
            }
            points.push(q);
        }
        let closure = dist(q, start);
        if draft.flag(c"closed") && points.len() > 1 && closure < 0.5 {
            points.pop();
        }
        Boundary {
            points,
            closure,
            error,
        }
    }
}

impl Boundary {
    fn apply(&self, mut row: PlanEdit<'_>, draft: PlanRef<'_>) {
        let original = row.view().field(c"pts");
        if original.count() as usize != self.points.len()
            || self
                .points
                .iter()
                .enumerate()
                .any(|(i, &p)| dist(p, original.at(i as i32).xy()) > 1e-8)
        {
            row.replace(c"pts", owned_ring(self.points.iter().copied()));
        }
        row.set_flag(c"closed", draft.flag(c"closed"));
        row.set_flag(c"showBearings", draft.flag(c"showBearings"));
        row.set_text(c"label", draft.text(c"label"));
        row.set_number(c"setback", draft.num(c"setback"));
    }

    fn summary(&self, closed: bool, metric: bool) -> String {
        if let Some(error) = self.error {
            return format!("Check the bearing and distance for leg {}.", error + 1);
        }
        if self.points.len() < 2 {
            return "Enter a bearing and distance.".into();
        }
        let (scale, unit) = parcel_units(metric);
        let total = path_length(self.points.len(), closed, |i| self.points[i]) * scale;
        if !closed {
            return format!("Length {total:.2} {unit}");
        }
        let area = outline_area(&self.points).abs();
        let closing = if self.closure < 0.5 {
            "Closes at the starting point.".into()
        } else {
            format!("Closing segment {:.3} {unit}", self.closure * scale)
        };
        format!(
            "Perimeter {total:.2} {unit}\n{} ({})\n{closing}",
            area_text(area, metric),
            parcel_area_text(area, metric)
        )
    }

    fn project(&self, width: i32, height: i32) -> Vec<tagPOINT> {
        let bounds = ring_bounds(&self.points);
        let center = mul(add(bounds.lo, bounds.hi), 0.5);
        let span = sub(bounds.hi, bounds.lo);
        let zoom =
            (f64::from(width - 42) / span.x.max(1.)).min(f64::from(height - 34) / span.y.max(1.));
        let origin = v(f64::from(width) * 0.5, f64::from(height) * 0.5);
        self.points
            .iter()
            .map(|&p| {
                let q = add(origin, mul(sub(p, center), zoom));
                tagPOINT {
                    x: round(q.x) as i32,
                    y: round(q.y) as i32,
                }
            })
            .collect()
    }

    fn draw(&self, canvas: &mut SavedDc, r: tagRECT, traverse: &Traverse, closed: bool) {
        const INK: u32 = 0x2a3b8c;
        const FILL: u32 = 0xebeff6;
        const ERROR: u32 = 0x2833a7;
        let closed = closed && self.points.len() >= 3;
        canvas.clear_window(r);
        let (text, background) = canvas.window_colors();
        let line = canvas.text_height().saturating_add(3);
        let bottom = r
            .bottom
            .saturating_sub(line.saturating_mul(3))
            .saturating_sub(5);
        let area = tagRECT {
            left: 4,
            right: r.right.saturating_sub(4),
            top: bottom,
            bottom: r.bottom.saturating_sub(2),
        };
        let label: Vec<_> = self
            .summary(closed, traverse.metric)
            .encode_utf16()
            .collect();
        canvas.diagram_caption(
            area,
            if self.error.is_some() { ERROR } else { text },
            &label,
            false,
        );
        if self.points.len() < 2 || bottom <= 36 || r.right < 50 {
            return;
        }
        let points = self.project(r.right, bottom);
        let first = points[0];
        let last = points[points.len() - 1];
        if closed {
            if let Some(pen) = Pen::invisible(1) {
                if let Some(stroke) = canvas.pen(&pen) {
                    stroke.polygon(&points, Some(FILL));
                }
            }
        }
        let Some(pen) = Pen::solid(2, INK) else {
            return;
        };
        if let Some(stroke) = canvas.pen(&pen) {
            stroke.line(&points);
        }
        if closed {
            let dash = (self.closure >= 0.5)
                .then(|| Pen::dashed(false, INK))
                .flatten();
            if let Some(stroke) = canvas.pen(dash.as_ref().unwrap_or(&pen)) {
                stroke.line(&[last, first]);
            };
        }
        let n = survey_leg(0., 14., traverse.north);
        let (dx, dy) = (round(n.x) as i32, round(n.y) as i32);
        let x = r.right - 20;
        if let Some(stroke) = canvas.pen(&pen) {
            let dots: Vec<_> = points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let radius = if i == 0 { 5 } else { 3 };
                    tagRECT {
                        left: p.x.saturating_sub(radius),
                        top: p.y.saturating_sub(radius),
                        right: p.x.saturating_add(radius + 1),
                        bottom: p.y.saturating_add(radius + 1),
                    }
                })
                .collect();
            stroke.ellipses(&dots, background);
        }
        canvas.text_at(
            tagPOINT {
                x: first.x + 5,
                y: first.y - line,
            },
            INK,
            wide_str!("1"),
        );
        let head = tagPOINT {
            x: x + dx,
            y: 23 + dy,
        };
        if let Some(stroke) = canvas.pen(&pen) {
            stroke.segment(
                tagPOINT {
                    x: x - dx,
                    y: 23 - dy,
                },
                head,
            );
        }
        canvas.text_at(
            tagPOINT {
                x: head.x - 4,
                y: head.y - line / 2,
            },
            INK,
            wide_str!("N"),
        );
    }
}

unsafe extern "C" fn parcel_diagram(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    token: *mut c_void,
) {
    let Some(traverse) = InspectorContext::<Traverse>::lookup(token) else {
        return;
    };
    let draft = unsafe { PlanRef::from_raw(draft) };
    let closed = draft.flag(c"closed");
    let path = traverse.trace(draft);
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        path.draw(&mut canvas, r, &traverse, closed);
    }
}

enum ParcelTarget {
    Existing(DrawingRow),
    New(V),
}

impl ParcelTarget {
    fn source<'a>(&self, drawing: PlanRef<'a>) -> Option<(PlanRef<'a>, V)> {
        match self {
            Self::New(start) => Some((PlanRef::empty(), *start)),
            Self::Existing(target) => {
                let row = drawing.field(c"propertyLines").at(target.locate(drawing)?);
                Some((row, row.field(c"pts").at(0).xy()))
            }
        }
    }

    fn install(
        &self,
        mut drawing: PlanEdit<'_>,
        draft: PlanRef<'_>,
        outline: &Boundary,
    ) -> Option<PlacedRow> {
        let group = c"propertyLines";
        let index = match self {
            Self::Existing(target) => target.locate(drawing.view())?,
            Self::New(_) => {
                let index = drawing.view().field(group).count();
                if drawing.append_entity(group, None).view().is_null() {
                    return None;
                }
                index
            }
        };
        let row = PlacedRow { group, index };
        outline.apply(row.edit(drawing), draft);
        Some(row)
    }
}

/// All field names, original values, and vertices belong to the modal
/// editor. Only the final apply step resolves the live destination again.
unsafe fn bearings(target: ParcelTarget, details: bool) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let generation = tool_generation();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some((row, start)) = target.source(drawing) else {
        return;
    };
    let Some((traverse, mut draft, mut fields)) = Traverse::prepare(drawing, row, start) else {
        unsafe {
            notice(wide_ptr!(
                "This boundary has too many survey legs to edit as a table."
            ))
        };
        return;
    };
    let title: &[u16] = if details {
        wide_str!("Property Line Specification")
    } else {
        wide_str!("Property Line by Bearings")
    };
    let mut page = if details {
        "Parcel".encode_utf16().chain([0]).collect()
    } else {
        parcel_page(0)
    };
    let traverse = std::rc::Rc::new(traverse);
    let Some(callback) = InspectorContext::register(traverse.clone()) else {
        return;
    };
    let outline = loop {
        let options = Inspector {
            initial_page: page.as_mut_ptr(),
            diagram: Some(parcel_diagram),
            context: callback.token(),
            ..Default::default()
        };
        if !unsafe { fields.edit_using(title, &mut draft, options) }
            || generation != tool_generation()
            || !unsafe { mark.current() }
        {
            return;
        }
        let path = traverse.trace(draft.view());
        if let Some(error) = path.error {
            let mut message:Vec<_>=format!("Check leg {}. Use a bearing like N 35 20 10 E or an azimuth like 125.5, plus a positive distance.",error+1)
                .encode_utf16().chain([0]).collect();
            unsafe { notice(message.as_mut_ptr()) };
            page = parcel_page(error);
        } else if path.points.len() < (sketch_minimum(draft.view().flag(c"closed")) as usize) {
            unsafe {
                notice(wide_ptr!(
                    "Enter at least two legs for a closed parcel or one leg for an open boundary."
                ))
            };
        } else {
            break path;
        }
        if generation != tool_generation() || !unsafe { mark.current() } {
            return;
        }
    };
    let Some(original) = DrawingMark::capture() else {
        return;
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(row) = target.install(drawing.reborrow(), draft.view(), &outline) else {
        return;
    };
    unsafe {
        select_one(row.edit(drawing).as_mut_ptr());
        changed(true);
    }
    if original.same_drawing() && draft.view().flag(c"closed") && outline.closure >= 0.5 {
        let (scale, unit) = parcel_units(traverse.metric);
        let mut message: Vec<_> = format!(
            "The final point was {:.2} {unit} from the start. A closing segment was added.",
            outline.closure * scale
        )
        .encode_utf16()
        .chain([0])
        .collect();
        unsafe { notice(message.as_mut_ptr()) };
    }
}

/// # Safety
/// Run on the active desktop thread. The identity is looked up within
/// the drawing before it can be read, including after modal callbacks.
#[no_mangle]
pub unsafe extern "C" fn survey_parcel(o: *mut Json) {
    if !editor_available() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if let Some(row) = DrawingRow::capture(drawing, c"propertyLines", o) {
        unsafe { bearings(ParcelTarget::Existing(row), true) };
    }
}

/// # Safety
/// Requires live editor controls and snap state on the desktop thread.
#[no_mangle]
pub unsafe extern "C" fn survey_click(p: V) -> bool {
    if !editor_available() || app().variant.get() != SITE_BEARINGS {
        return false;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return true;
    };
    if !unsafe { switch_tool(SELECT_TOOL) && mark.current() } {
        return true;
    }
    let dispatch = PointerDispatch::current();
    let start = unsafe { snap_position(p, false, false, false, false) };
    if dispatch == PointerDispatch::current() && unsafe { mark.current() } {
        unsafe { bearings(ParcelTarget::New(start), false) };
    }
    true
}

/// # Safety
/// Requires an active document and desktop on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn survey_command(cmd: i32) -> bool {
    if !editor_available() || !matches!(cmd, SITE_IMPORT | SITE_BEARINGS) {
        return false;
    }
    if !unsafe { navigate_site() } {
        return true;
    }
    if cmd == SITE_IMPORT {
        unsafe { import_data() };
    } else {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if let Some(row) = DrawingRow::capture(drawing, c"propertyLines", app().sel.get()) {
            unsafe { bearings(ParcelTarget::Existing(row), false) };
        } else {
            unsafe { begin_variant(SITE_POINT, SITE_BEARINGS, None) };
        }
    }
    true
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
    fn earlier_survey_preview_stays_live_when_units_change_or_the_dialog_closes() {
        let source = File::new("previews", b"1,2,3\n4,5,6\n");
        let mut import = SurveyImport {
            file: std::fs::File::open(&source.path).unwrap(),
            info: source.layout(),
            cloud: std::rc::Rc::default(),
            stamp: None,
            existing: SURVEY_LIMIT - 1,
        };
        let mut draft = import.settings(PlanRef::empty(), Bounds::default(), v(0., 0.));
        assert!(import.update(draft.view()).is_err());
        draft.edit().set_flag(c"replace", true);
        let feet = import.update(draft.view()).unwrap();
        draft.edit().set_text(c"unit", c"in");
        let inches = import.update(draft.view()).unwrap();
        assert!(std::rc::Rc::ptr_eq(
            &inches,
            &import.update(draft.view()).unwrap()
        ));
        std::mem::drop(import);
        assert_eq!(feet.data[1].z, 72.);
        assert_eq!(inches.data[1].z, 6.);
    }

    impl SurveyInput for std::io::Cursor<Vec<u8>> {
        fn restart(&mut self) -> bool {
            self.set_position(0);
            true
        }
    }

    #[test]
    fn survey_rows_discard_one_overlong_record_and_keep_an_unterminated_last_row() {
        let mut bytes = b"1,2,3".to_vec();
        bytes.resize(SURVEY_LINE - 2, b' ');
        bytes.extend_from_slice(b"\n4,5,6");
        bytes.resize(SURVEY_LINE * 5, b' ');
        bytes.extend_from_slice(b"\n7,8,9");
        let mut input = std::io::Cursor::new(bytes);
        let mut rows = SurveyRows::new(&mut input);
        let mut state = RowState::default();
        let mut row = [0.; SURVEY_COLUMNS];
        assert!(rows.next(&mut state, &mut row, &mut |_| {}).unwrap());
        assert_eq!(&row[..3], &[1., 2., 3.]);
        assert!(rows.next(&mut state, &mut row, &mut |_| {}).unwrap());
        assert_eq!(&row[..3], &[7., 8., 9.]);
        assert_eq!(state.skipped, 1);
        assert!(!rows.next(&mut state, &mut row, &mut |_| {}).unwrap());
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
