// Solar position (NOAA Solar Calculator algorithm, after Meeus "Astronomical
// Algorithms"), sunrise / solar noon / sunset, daylight-saving rules and the
// sun's direction in the 3D world. Pure functions: no DOM, no three.js.
//
// Conventions
//   - latitude: degrees north positive; longitude: degrees EAST positive
//     (so the Americas are negative, as in the plan settings).
//   - utcOffset: the site's STANDARD time zone in hours (e.g. -7 for MST).
//   - "clock" minutes are local wall-clock minutes after midnight, which
//     include one extra hour while daylight saving time is in effect.
//   - azimuth: degrees clockwise from true north (90 = east, 180 = south).
//   - elevation (altitude): degrees above the horizon, corrected for
//     atmospheric refraction like the NOAA calculator.

const RAD = Math.PI / 180;
const DEG = 180 / Math.PI;

export interface YMD {
  y: number;
  m: number;
  d: number;
}

const pad = (n: number): string => String(n).padStart(2, '0');

/** "YYYY-MM-DD" -> {y, m, d}, or null when it is not a real calendar date. */
export function parseDate(text: string): YMD | null {
  const m = /^(-?\d{1,4})-(\d{1,2})-(\d{1,2})$/.exec(String(text ?? '').trim());
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  if (mo < 1 || mo > 12 || d < 1 || d > daysInMonth(y, mo)) return null;
  return { y, m: mo, d };
}

export function formatDate(p: YMD): string {
  return `${String(p.y).padStart(4, '0')}-${pad(p.m)}-${pad(p.d)}`;
}

export function isLeapYear(y: number): boolean {
  return (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0;
}

export function daysInMonth(y: number, m: number): number {
  return [31, isLeapYear(y) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1] ?? 30;
}

/** Day of the week, 0 = Sunday. */
export function dayOfWeek(p: YMD): number {
  return (Math.floor(julianDay(p) + 1.5) % 7 + 7) % 7;
}

/** Day of the year, 1 = January 1. */
export function dayOfYear(p: YMD): number {
  let n = p.d;
  for (let m = 1; m < p.m; m++) n += daysInMonth(p.y, m);
  return n;
}

/** The date `days` after p (negative = before). */
export function addDays(p: YMD, days: number): YMD {
  const jd = Math.floor(julianDay(p) + 0.5) + days;
  return fromJulianDayNumber(jd);
}

/** Julian day at 0h UT of a Gregorian calendar date. */
export function julianDay(p: YMD): number {
  let { y, m } = p;
  if (m <= 2) {
    y -= 1;
    m += 12;
  }
  const A = Math.floor(y / 100);
  const B = 2 - A + Math.floor(A / 4);
  return Math.floor(365.25 * (y + 4716)) + Math.floor(30.6001 * (m + 1)) + p.d + B - 1524.5;
}

function fromJulianDayNumber(jdn: number): YMD {
  // Fliegel & Van Flandern
  let l = jdn + 68569;
  const n = Math.floor((4 * l) / 146097);
  l = l - Math.floor((146097 * n + 3) / 4);
  const i = Math.floor((4000 * (l + 1)) / 1461001);
  l = l - Math.floor((1461 * i) / 4) + 31;
  const j = Math.floor((80 * l) / 2447);
  const d = l - Math.floor((2447 * j) / 80);
  l = Math.floor(j / 11);
  const m = j + 2 - 12 * l;
  const y = 100 * (n - 49) + i + l;
  return { y, m, d };
}

// ---------------------------------------------------------------------------
// Sun geometry (NOAA)

interface SunGeometry {
  /** Declination, degrees. */
  declination: number;
  /** Equation of time, minutes. */
  eqOfTime: number;
}

/** Declination and equation of time at a Julian day (NOAA spreadsheet). */
function sunGeometry(jd: number): SunGeometry {
  const T = (jd - 2451545) / 36525;
  const L0 = mod(280.46646 + T * (36000.76983 + T * 0.0003032), 360);
  const M = 357.52911 + T * (35999.05029 - 0.0001537 * T);
  const e = 0.016708634 - T * (0.000042037 + 0.0000001267 * T);
  const C =
    Math.sin(M * RAD) * (1.914602 - T * (0.004817 + 0.000014 * T)) +
    Math.sin(2 * M * RAD) * (0.019993 - 0.000101 * T) +
    Math.sin(3 * M * RAD) * 0.000289;
  const trueLong = L0 + C;
  const omega = 125.04 - 1934.136 * T;
  const appLong = trueLong - 0.00569 - 0.00478 * Math.sin(omega * RAD);
  const meanObliq = 23 + (26 + (21.448 - T * (46.815 + T * (0.00059 - T * 0.001813))) / 60) / 60;
  const obliq = meanObliq + 0.00256 * Math.cos(omega * RAD);
  const declination = Math.asin(Math.sin(obliq * RAD) * Math.sin(appLong * RAD)) * DEG;
  const y = Math.tan((obliq / 2) * RAD) ** 2;
  const eqOfTime =
    4 *
    DEG *
    (y * Math.sin(2 * L0 * RAD) -
      2 * e * Math.sin(M * RAD) +
      4 * e * y * Math.sin(M * RAD) * Math.cos(2 * L0 * RAD) -
      0.5 * y * y * Math.sin(4 * L0 * RAD) -
      1.25 * e * e * Math.sin(2 * M * RAD));
  return { declination, eqOfTime };
}

function mod(a: number, n: number): number {
  return ((a % n) + n) % n;
}

/** Atmospheric refraction in degrees for a geometric elevation (NOAA approximation). */
export function refraction(elevation: number): number {
  if (elevation > 85) return 0;
  const te = Math.tan(elevation * RAD);
  let arcsec: number;
  if (elevation > 5) arcsec = 58.1 / te - 0.07 / te ** 3 + 0.000086 / te ** 5;
  else if (elevation > -0.575) arcsec = 1735 + elevation * (-518.2 + elevation * (103.4 + elevation * (-12.79 + elevation * 0.711)));
  else arcsec = -20.772 / te;
  return arcsec / 3600;
}

export interface SolarPosition {
  /** Degrees clockwise from true north. */
  azimuth: number;
  /** Degrees above the horizon (refraction-corrected). */
  elevation: number;
  /** Geometric elevation without refraction. */
  trueElevation: number;
  declination: number;
  /** Minutes. */
  eqOfTime: number;
  /** Degrees; negative before solar noon. */
  hourAngle: number;
}

export interface SolarInput {
  latitude: number;
  longitude: number;
  /** "YYYY-MM-DD" (local date). */
  date: string;
  /** Local STANDARD time, minutes after midnight (may run past 1440 or below 0). */
  minutes: number;
  /** Standard time zone, hours east of UTC. */
  utcOffset: number;
}

/** Sun azimuth/elevation for a place and local standard time (NOAA). */
export function solarPosition(input: SolarInput): SolarPosition {
  const p = parseDate(input.date) ?? { y: 2000, m: 6, d: 21 };
  const lat = clamp(input.latitude, -89.9999, 89.9999);
  const lon = input.longitude;
  const jd = julianDay(p) + input.minutes / 1440 - input.utcOffset / 24;
  const { declination, eqOfTime } = sunGeometry(jd);
  const trueSolarTime = mod(input.minutes + eqOfTime + 4 * lon - 60 * input.utcOffset, 1440);
  const hourAngle = trueSolarTime / 4 < 0 ? trueSolarTime / 4 + 180 : trueSolarTime / 4 - 180;
  const cosZen = clamp(
    Math.sin(lat * RAD) * Math.sin(declination * RAD) + Math.cos(lat * RAD) * Math.cos(declination * RAD) * Math.cos(hourAngle * RAD),
    -1,
    1,
  );
  const zenith = Math.acos(cosZen) * DEG;
  const trueElevation = 90 - zenith;
  const sinZen = Math.sin(zenith * RAD);
  let azimuth: number;
  if (Math.abs(sinZen) < 1e-9) azimuth = lat > declination ? 180 : 0;
  else {
    const cosAz = clamp((Math.sin(lat * RAD) * cosZen - Math.sin(declination * RAD)) / (Math.cos(lat * RAD) * sinZen), -1, 1);
    const a = Math.acos(cosAz) * DEG;
    azimuth = hourAngle > 0 ? mod(a + 180, 360) : mod(540 - a, 360);
  }
  return {
    azimuth,
    elevation: trueElevation + refraction(trueElevation),
    trueElevation,
    declination,
    eqOfTime,
    hourAngle,
  };
}

export interface SunTimes {
  /** Local standard time in minutes, or null when the sun does not rise/set that day. */
  sunrise: number | null;
  sunset: number | null;
  /** Solar noon, local standard minutes. */
  noon: number;
  /** 'day' = midnight sun, 'night' = polar night, null = normal day. */
  polar: 'day' | 'night' | null;
  /** Length of daylight in minutes. */
  dayLength: number;
}

/**
 * Sunrise, solar noon and sunset (local standard time, minutes) for a date.
 * Uses the NOAA definition (sun's upper limb at -0.833° incl. refraction),
 * iterated so the sun's geometry is evaluated at each event's own time.
 */
export function sunTimes(latitude: number, longitude: number, date: string, utcOffset: number): SunTimes {
  const p = parseDate(date) ?? { y: 2000, m: 6, d: 21 };
  const lat = clamp(latitude, -89.9999, 89.9999);
  const jd0 = julianDay(p);
  const at = (minutes: number): SunGeometry => sunGeometry(jd0 + minutes / 1440 - utcOffset / 24);
  const noonAt = (g: SunGeometry): number => 720 - 4 * longitude - g.eqOfTime + utcOffset * 60;
  let noon = noonAt(at(720));
  noon = noonAt(at(noon));
  const haFor = (g: SunGeometry): number | 'day' | 'night' => {
    const c =
      Math.cos(90.833 * RAD) / (Math.cos(lat * RAD) * Math.cos(g.declination * RAD)) - Math.tan(lat * RAD) * Math.tan(g.declination * RAD);
    if (c > 1) return 'night';
    if (c < -1) return 'day';
    return Math.acos(c) * DEG;
  };
  const event = (sign: -1 | 1): number | 'day' | 'night' => {
    let t = noon;
    let g = at(t);
    for (let i = 0; i < 3; i++) {
      const ha = haFor(g);
      if (typeof ha !== 'number') return ha;
      t = noonAt(g) + sign * ha * 4;
      g = at(t);
    }
    const ha = haFor(g);
    return typeof ha === 'number' ? noonAt(g) + sign * ha * 4 : ha;
  };
  const rise = event(-1);
  const set = event(1);
  if (typeof rise !== 'number' || typeof set !== 'number') {
    const polar = typeof rise === 'string' ? rise : (set as 'day' | 'night');
    return { sunrise: null, sunset: null, noon, polar, dayLength: polar === 'day' ? 1440 : 0 };
  }
  return { sunrise: rise, sunset: set, noon, polar: null, dayLength: set - rise };
}

// ---------------------------------------------------------------------------
// Daylight saving time

/**
 * DST rule families. Transitions are applied by date (the hour of the change
 * does not matter for sun studies):
 *   na — US / Canada: second Sunday of March to the first Sunday of November
 *   eu — Europe: last Sunday of March to the last Sunday of October
 *   au — Australia: first Sunday of October to the first Sunday of April
 *   nz — New Zealand: last Sunday of September to the first Sunday of April
 *   cl — Chile / South America: first Sunday of September to the first Sunday of April
 */
export type DstRule = 'na' | 'eu' | 'au' | 'nz' | 'cl';

/** The DST rule that applies at a location (by hemisphere and region). */
export function dstRuleFor(latitude: number, longitude: number): DstRule {
  if (latitude >= 0) return longitude < -30 ? 'na' : 'eu';
  if (longitude > 165 || longitude < -170) return 'nz';
  if (longitude < -30) return 'cl';
  return 'au';
}

/** The n-th (1-based) Sunday of a month, or the last one for n = -1; returns the day of the month. */
export function nthSunday(y: number, m: number, n: number): number {
  if (n > 0) {
    const first = dayOfWeek({ y, m, d: 1 });
    return 1 + ((7 - first) % 7) + (n - 1) * 7;
  }
  const last = daysInMonth(y, m);
  return last - dayOfWeek({ y, m, d: last });
}

const before = (p: YMD, m: number, d: number): boolean => p.m < m || (p.m === m && p.d < d);

/** Is daylight saving time in effect on this date under the location's rule? */
export function isDstInEffect(date: string, latitude: number, longitude: number): boolean {
  const p = parseDate(date);
  if (!p) return false;
  const y = p.y;
  switch (dstRuleFor(latitude, longitude)) {
    case 'na':
      return !before(p, 3, nthSunday(y, 3, 2)) && before(p, 11, nthSunday(y, 11, 1));
    case 'eu':
      return !before(p, 3, nthSunday(y, 3, -1)) && before(p, 10, nthSunday(y, 10, -1));
    case 'au':
      return before(p, 4, nthSunday(y, 4, 1)) || !before(p, 10, nthSunday(y, 10, 1));
    case 'nz':
      return before(p, 4, nthSunday(y, 4, 1)) || !before(p, 9, nthSunday(y, 9, -1));
    case 'cl':
      return before(p, 4, nthSunday(y, 4, 1)) || !before(p, 9, nthSunday(y, 9, 1));
  }
}

// ---------------------------------------------------------------------------
// Sun settings -> position

/** The sun settings stored in the plan (PlanSettings.sun). */
export interface SunSettings {
  /** Local date "YYYY-MM-DD". */
  date: string;
  /** Local clock time, minutes after midnight (includes DST when in effect). */
  minutes: number;
  /** Standard time zone, hours east of UTC (e.g. -6 for Central time). */
  utcOffset: number;
  /** Observe daylight saving time (clocks go forward one hour in summer). */
  dst: boolean;
  /**
   * true: calculate the sun from location, date and time (a Chief Architect
   * "Sun Angle"); false: a generic sun at the fixed azimuth/elevation below.
   */
  auto: boolean;
  /** Generic sun direction, degrees clockwise from north (used when auto is false). */
  azimuth?: number;
  /** Generic sun altitude in degrees (used when auto is false). */
  elevation?: number;
  /** Name of the city preset the location came from, if any. */
  city?: string;
}

export interface Location {
  latitude: number;
  longitude: number;
}

/** Hours to add to UTC for the local clock on that date (standard offset + DST). */
export function clockOffset(sun: Pick<SunSettings, 'date' | 'utcOffset' | 'dst'>, loc: Location): number {
  return sun.utcOffset + (sun.dst && isDstInEffect(sun.date, loc.latitude, loc.longitude) ? 1 : 0);
}

/** Clock minutes -> local standard minutes on that date. */
export function clockToStandard(sun: Pick<SunSettings, 'date' | 'utcOffset' | 'dst'>, loc: Location, clockMinutes: number): number {
  return clockMinutes - (clockOffset(sun, loc) - sun.utcOffset) * 60;
}

/** Local standard minutes -> clock minutes on that date. */
export function standardToClock(sun: Pick<SunSettings, 'date' | 'utcOffset' | 'dst'>, loc: Location, standardMinutes: number): number {
  return standardMinutes + (clockOffset(sun, loc) - sun.utcOffset) * 60;
}

/** Sun position for the plan's sun settings (generic sun when auto is off). */
export function sunPositionFor(sun: SunSettings, loc: Location): { azimuth: number; elevation: number } {
  if (!sun.auto) return { azimuth: mod(sun.azimuth ?? 225, 360), elevation: clamp(sun.elevation ?? 45, -90, 90) };
  const p = solarPosition({
    latitude: loc.latitude,
    longitude: loc.longitude,
    date: sun.date,
    minutes: clockToStandard(sun, loc, sun.minutes),
    utcOffset: sun.utcOffset,
  });
  return { azimuth: p.azimuth, elevation: p.elevation };
}

/** Sunrise / noon / sunset as local CLOCK minutes (DST applied). */
export function clockSunTimes(sun: Pick<SunSettings, 'date' | 'utcOffset' | 'dst'>, loc: Location): SunTimes {
  const t = sunTimes(loc.latitude, loc.longitude, sun.date, sun.utcOffset);
  const shift = (clockOffset(sun, loc) - sun.utcOffset) * 60;
  return {
    ...t,
    sunrise: t.sunrise === null ? null : t.sunrise + shift,
    sunset: t.sunset === null ? null : t.sunset + shift,
    noon: t.noon + shift,
  };
}

/**
 * Unit vector pointing from the house toward the sun in world coordinates
 * (X = plan x, Y up, Z = plan y). `northAngle` is the plan's north direction
 * in degrees clockwise from plan "up" (PlanSettings.northAngle).
 */
export function sunDirection(azimuth: number, elevation: number, northAngle: number): { x: number; y: number; z: number } {
  const h = (northAngle + azimuth) * RAD;
  const e = elevation * RAD;
  return { x: Math.cos(e) * Math.sin(h), y: Math.sin(e), z: -Math.cos(e) * Math.cos(h) };
}

/** Compass name of an azimuth ("N", "NNE", ... ). */
export function compassName(azimuth: number): string {
  const names = ['N', 'NNE', 'NE', 'ENE', 'E', 'ESE', 'SE', 'SSE', 'S', 'SSW', 'SW', 'WSW', 'W', 'WNW', 'NW', 'NNW'];
  return names[Math.round(mod(azimuth, 360) / 22.5) % 16];
}

/** "2:05 PM" (12-hour) or "14:05" (24-hour) for minutes after midnight. */
export function formatClock(minutes: number, h24 = false): string {
  const total = Math.round(mod(minutes, 1440));
  const h = Math.floor(total / 60) % 24;
  const m = total % 60;
  if (h24) return `${pad(h)}:${pad(m)}`;
  const h12 = h % 12 === 0 ? 12 : h % 12;
  return `${h12}:${pad(m)} ${h < 12 ? 'AM' : 'PM'}`;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const MONTHS_LONG = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/** "Jun 21, 2026" (or "June 21, 2026" with long). */
export function formatDateLabel(date: string, long = false): string {
  const p = parseDate(date);
  if (!p) return date;
  return `${(long ? MONTHS_LONG : MONTHS)[p.m - 1]} ${p.d}, ${p.y}`;
}

export function monthName(m: number, long = false): string {
  return (long ? MONTHS_LONG : MONTHS)[(m - 1 + 12) % 12];
}

/** "UTC−6", "UTC+5:30" */
export function formatUtcOffset(hours: number): string {
  const sign = hours < 0 ? '−' : '+';
  const a = Math.abs(hours);
  const h = Math.floor(a);
  const m = Math.round((a - h) * 60);
  return `UTC${hours === 0 ? '' : sign}${hours === 0 ? '' : h}${m ? `:${pad(m)}` : ''}`;
}

/** Standard time zone offset estimated from longitude (whole hours). */
export function utcOffsetForLongitude(longitude: number): number {
  return Math.max(-12, Math.min(14, Math.round(longitude / 15)));
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}
