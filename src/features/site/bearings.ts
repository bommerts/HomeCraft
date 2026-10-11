// Surveyor bearings and distances (pure, no DOM).
//
// Directions are stored as azimuths: degrees clockwise from true north,
// 0 <= az < 360. Quadrant bearings ("N 89°48'30\" W") and azimuths
// ("Az 270°11'30\"", "270.1917") are both accepted when parsing. The plan's
// north is PlanSettings.northAngle degrees clockwise from plan "up" (-y).

import type { Vec2 } from '../../core/geometry';

const EPS = 1e-9;

/** Normalize an angle in degrees to [0, 360). */
export function normDeg(a: number): number {
  const r = ((a % 360) + 360) % 360;
  return Math.abs(r - 360) < 1e-9 ? 0 : r;
}

/** Degrees -> whole degrees, minutes and (rounded) seconds with carries. */
export function toDMS(deg: number, secondDecimals = 0): { d: number; m: number; s: number } {
  const f = Math.pow(10, secondDecimals);
  let total = Math.round(Math.abs(deg) * 3600 * f) / f;
  const d = Math.floor(total / 3600 + EPS);
  total -= d * 3600;
  const m = Math.floor(total / 60 + EPS);
  let s = total - m * 60;
  if (s < 0) s = 0;
  return { d, m, s: Math.round(s * f) / f };
}

const two = (n: number): string => (n < 10 ? `0${n}` : String(n));

function dmsText(deg: number): string {
  const { d, m, s } = toDMS(deg);
  return `${d}°${two(m)}'${two(Math.round(s))}"`;
}

/**
 * Parse an angle written as degrees/minutes/seconds: 89°48'30", 89d 48' 30",
 * 89-48-30, 89 48 30, 89°48.5', or decimal degrees (89.8083). Returns degrees.
 */
export function parseDMS(text: string): number | null {
  let t = text
    .trim()
    .toUpperCase()
    .replace(/[’′‘`]/g, "'")
    .replace(/[”″“]/g, '"')
    .replace(/''/g, '"')
    .replace(/º/g, '°')
    .replace(/DEGREES|DEGREE|DEG/g, '°')
    .replace(/MINUTES|MINUTE|MIN/g, "'")
    .replace(/SECONDS|SECOND|SEC/g, '"');
  if (!t) return null;
  // Letter markers: 89D48M30S
  t = t.replace(/(\d)\s*D/g, '$1°').replace(/(\d)\s*M/g, "$1'").replace(/(\d)\s*S/g, '$1"');
  const re = /(\d+(?:\.\d*)?|\.\d+)\s*(°|'|")?/g;
  const parts: { v: number; unit: string | undefined }[] = [];
  let rest = t;
  let m: RegExpExecArray | null;
  while ((m = re.exec(t))) parts.push({ v: parseFloat(m[1]), unit: m[2] });
  rest = t.replace(re, '').replace(/[\s,\-]/g, '');
  if (rest.length || !parts.length || parts.length > 3) return null;
  let deg = 0;
  let min = 0;
  let sec = 0;
  const seen = new Set<string>();
  const order = ['°', "'", '"'];
  let next = 0;
  for (const p of parts) {
    let unit = p.unit;
    if (!unit) {
      // Positional: the next unused unit after the last one given.
      unit = order[next];
      if (!unit) return null;
    }
    if (seen.has(unit)) return null;
    const idx = order.indexOf(unit);
    if (idx < next) return null;
    next = idx + 1;
    seen.add(unit);
    if (unit === '°') deg = p.v;
    else if (unit === "'") min = p.v;
    else sec = p.v;
  }
  if (min >= 60 || sec >= 60) return null;
  return deg + min / 60 + sec / 3600;
}

/**
 * Parse a bearing into an azimuth in degrees (clockwise from north).
 * Quadrant: "N 89°48'30\" W", "s45e", "N 90 E". Azimuth: "Az 270°11'30\"",
 * "AZ=123.5", "123-45-10" (a bare angle is an azimuth).
 */
export function parseBearing(text: string): number | null {
  const t = text.trim().toUpperCase();
  if (!t) return null;
  const q = /^([NS])\s*(.*?)\s*([EW])$/.exec(t);
  if (q) {
    const a = q[2].trim() === '' ? 0 : parseDMS(q[2]);
    if (a === null || a > 90 + EPS) return null;
    const ns = q[1];
    const ew = q[3];
    if (ns === 'N' && ew === 'E') return normDeg(a);
    if (ns === 'S' && ew === 'E') return normDeg(180 - a);
    if (ns === 'S' && ew === 'W') return normDeg(180 + a);
    return normDeg(360 - a);
  }
  // Due directions on their own: "N", "EAST"...
  const due: Record<string, number> = { N: 0, NORTH: 0, E: 90, EAST: 90, S: 180, SOUTH: 180, W: 270, WEST: 270 };
  if (t in due) return due[t];
  const az = /^(?:AZ(?:IMUTH)?\s*[.:=]?\s*)?(.+)$/.exec(t);
  if (!az) return null;
  const a = parseDMS(az[1]);
  if (a === null || a >= 360 + EPS) return null;
  return normDeg(a);
}

/** Quadrant bearing text for an azimuth: N 89°48'30" W. */
export function formatBearing(azimuth: number): string {
  // Round to whole seconds first so a value that rounds up to the next quadrant reads correctly.
  const az = normDeg(Math.round(normDeg(azimuth) * 3600) / 3600);
  if (az <= 90) return `N ${dmsText(az)} E`;
  if (az <= 180) return `S ${dmsText(180 - az)} E`;
  if (az < 270) return `S ${dmsText(az - 180)} W`;
  return `N ${dmsText(360 - az)} W`;
}

/** Azimuth text: Az 270°11'30". */
export function formatAzimuth(azimuth: number): string {
  return `Az ${dmsText(normDeg(Math.round(normDeg(azimuth) * 3600) / 3600))}`;
}

/** Unit plan vector of an azimuth (plan y runs down; north is northAngle° clockwise from up). */
export function azimuthToVector(azimuth: number, northAngle = 0): Vec2 {
  const a = ((azimuth + northAngle) * Math.PI) / 180;
  const x = Math.sin(a);
  const y = -Math.cos(a);
  return { x: Math.abs(x) < 1e-12 ? 0 : x, y: Math.abs(y) < 1e-12 ? 0 : y };
}

/** Azimuth of a plan direction (inverse of azimuthToVector). */
export function vectorToAzimuth(v: Vec2, northAngle = 0): number {
  const a = (Math.atan2(v.x, -v.y) * 180) / Math.PI;
  return normDeg(a - northAngle);
}

export interface Leg {
  /** Azimuth in degrees clockwise from north. */
  azimuth: number;
  /** Horizontal distance in inches. */
  distance: number;
}

/** Corner points of a traverse: the start, then the end of each leg. */
export function legsToPoints(start: Vec2, legs: Leg[], northAngle = 0): Vec2[] {
  const out: Vec2[] = [{ ...start }];
  let p = { ...start };
  for (const l of legs) {
    const u = azimuthToVector(l.azimuth, northAngle);
    p = { x: p.x + u.x * l.distance, y: p.y + u.y * l.distance };
    out.push({ x: Math.round(p.x * 1e6) / 1e6, y: Math.round(p.y * 1e6) / 1e6 });
  }
  return out;
}

/** Legs between consecutive points (closing leg included when `closed`). */
export function pointsToLegs(pts: Vec2[], closed: boolean, northAngle = 0): Leg[] {
  const out: Leg[] = [];
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    const v = { x: b.x - a.x, y: b.y - a.y };
    out.push({ azimuth: vectorToAzimuth(v, northAngle), distance: Math.hypot(v.x, v.y) });
  }
  return out;
}

/**
 * A surveyor's distance: "120.50'", "120.5 ft", "36.73m", "120' 6\"".
 * A bare number is feet (imperial) or meters (metric).
 */
export function parseSurveyDistance(text: string, metric = false): number | null {
  const t = text.trim().replace(/,/g, '').replace(/[’′]/g, "'").replace(/[”″]/g, '"');
  if (!t) return null;
  const bare = /^(\d+(?:\.\d*)?|\.\d+)$/.exec(t);
  if (bare) {
    const n = parseFloat(bare[1]);
    return metric ? n / 0.0254 : n * 12;
  }
  const m = /^(\d+(?:\.\d*)?|\.\d+)\s*(m|cm|mm)$/i.exec(t);
  if (m) {
    const n = parseFloat(m[1]);
    const u = m[2].toLowerCase();
    return u === 'm' ? n / 0.0254 : u === 'cm' ? n / 2.54 : n / 25.4;
  }
  const ft = /^(\d+(?:\.\d*)?|\.\d+)\s*(?:'|ft|feet|foot)\s*(?:(\d+(?:\.\d*)?)\s*(?:"|in)?)?$/i.exec(t);
  if (ft) return parseFloat(ft[1]) * 12 + (ft[2] ? parseFloat(ft[2]) : 0);
  const inch = /^(\d+(?:\.\d*)?|\.\d+)\s*(?:"|in|inch|inches)$/i.exec(t);
  if (inch) return parseFloat(inch[1]);
  return null;
}

/** "120.50'" (decimal feet, imperial) or "36.73 m". */
export function formatSurveyDistance(inches: number, metric = false): string {
  if (metric) return `${(inches * 0.0254).toFixed(2)} m`;
  return `${(inches / 12).toFixed(2)}'`;
}

/** Signed shoelace area (plan x/y algebra). */
export function signedArea(pts: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}
