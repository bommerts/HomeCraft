// Plan symbols for ceilings (layer 'ceiling-lines'): dashed tray and coffer
// outlines, vault slope arrows, cathedral ridge lines and a ceiling note
// under the room label ("VAULTED CLG 6/12", "TRAY CLG", "CLG 9' 0\"").

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, labelPoint, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level } from '../../core/model';
import { registerDrawer, registerLayer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { lineAlongU, lineIntervals, type RoomFrame } from './geom';
import { resolveCeiling, type ResolvedCeiling } from './resolve';
import { pitchText } from './spec';

registerLayer({ id: 'ceiling-lines', name: 'Ceiling Lines & Notes', group: 'Architectural', order: 17 });

const INK = '#6c675b';
const DASHED: Stroke = { color: INK, width: 0.85, dash: [7, 4] };
const THIN: Stroke = { color: INK, width: 0.6 };
const RIDGE: Stroke = { color: INK, width: 1, dash: [16, 4, 3, 4] };
const NOTE = '#5c574b';

/** Plan point of local frame coordinates (s along u, t along v). */
const at = (f: RoomFrame, s: number, t: number): Vec2 => add(scale(f.u, s), scale(f.v, t));

/** A slope arrow from `a` to `b` (pointing up the slope) with a filled head. */
function arrow(d: DrawingBuilder, a: Vec2, b: Vec2, head: number): void {
  const L = Math.hypot(b.x - a.x, b.y - a.y);
  if (L < head * 2) return;
  const u = { x: (b.x - a.x) / L, y: (b.y - a.y) / L };
  const n = { x: -u.y, y: u.x };
  const base = sub(b, scale(u, head));
  d.line(a, base, THIN);
  d.polygon([b, add(base, scale(n, head * 0.35)), sub(base, scale(n, head * 0.35))], { fill: INK });
}

/** Text angle that reads left-to-right (or bottom-to-top) along direction u. */
function readable(u: Vec2): number {
  let a = Math.atan2(u.y, u.x);
  if (a > Math.PI / 2 + 1e-6) a -= Math.PI;
  if (a <= -Math.PI / 2 + 1e-6) a += Math.PI;
  return a;
}

function inside(r: ResolvedCeiling, ...pts: Vec2[]): boolean {
  return pts.every((p) => pointInPolygon(p, r.room.inner));
}

function drawVault(d: DrawingBuilder, r: ResolvedCeiling): void {
  const f = r.frame;
  const S = f.s1 - f.s0;
  const T = f.t1 - f.t0;
  if (S < 24 || T < 24) return;
  const s = f.s0 + S * 0.22;
  const head = Math.min(9, T * 0.08);
  if (r.type === 'vaulted') {
    const low = r.lowAtMax ? f.t1 : f.t0;
    const high = r.lowAtMax ? f.t0 : f.t1;
    const a = at(f, s, low + (high - low) * 0.2);
    const b = at(f, s, low + (high - low) * 0.8);
    if (!inside(r, a, b)) return;
    arrow(d, a, b, head);
    const mid = scale(add(a, b), 0.5);
    const dir = sub(b, a);
    d.text(add(mid, scale(f.u, 6)), pitchText(r.spec.pitch), { size: 5, color: NOTE, italic: true, angle: readable(dir), baseline: 'top' });
    return;
  }
  // Cathedral: the ridge down the middle and arrows up from both walls.
  if (r.followsRoof) return;
  const mid = (f.t0 + f.t1) / 2;
  const ridge = lineAlongU(f, mid);
  for (const [t0, t1] of lineIntervals(r.room.inner, [], ridge)) d.line(add(ridge.p, scale(ridge.d, t0)), add(ridge.p, scale(ridge.d, t1)), RIDGE);
  for (const [from, to] of [
    [f.t0 + T * 0.12, mid - T * 0.08],
    [f.t1 - T * 0.12, mid + T * 0.08],
  ]) {
    const a = at(f, s, from);
    const b = at(f, s, to);
    if (inside(r, a, b)) arrow(d, a, b, head);
  }
}

function drawTray(d: DrawingBuilder, r: ResolvedCeiling): void {
  const t = r.tray;
  if (!t) return;
  d.polygon(t.inner, { stroke: DASHED });
  if (!t.sloped) return;
  d.polygon(t.top, { stroke: DASHED });
  for (let i = 0; i < t.inner.length; i++) d.line(t.inner[i], t.top[i], THIN);
}

function drawCoffers(d: DrawingBuilder, r: ResolvedCeiling): void {
  const c = r.coffers;
  if (!c?.band) return;
  d.polygon(c.band, { stroke: DASHED });
  const w = r.spec.beamWidth / 2;
  for (const b of c.beams) {
    const L = Math.hypot(b.b.x - b.a.x, b.b.y - b.a.y);
    if (L < 1e-6) continue;
    const n = { x: (-(b.b.y - b.a.y) / L) * w, y: ((b.b.x - b.a.x) / L) * w };
    d.line(add(b.a, n), add(b.b, n), DASHED);
    d.line(sub(b.a, n), sub(b.b, n), DASHED);
  }
}

/** The ceiling note shown under the room's label, or null. */
export function ceilingNote(r: ResolvedCeiling, level: Level): string | null {
  const s = r.spec;
  const height = r.explicit && Math.abs(r.base - level.height) > 0.01 ? ` ${formatLength(r.base)}` : '';
  switch (r.type) {
    case 'none':
      return r.noCeilingReason || !r.room.tag?.ceiling ? null : 'NO CEILING';
    case 'flat':
      return height ? `CLG${height}` : null;
    case 'vaulted':
      return `VAULTED CLG ${pitchText(s.pitch)}`;
    case 'cathedral':
      if (r.followsRoof) return r.ceilingPlanes ? 'VAULTED CLG (CLG PLANES)' : 'CATHEDRAL CLG (ROOF)';
      return `CATHEDRAL CLG ${pitchText(s.pitch)}`;
    case 'tray':
      return `TRAY CLG${height}`;
    case 'coffered':
      return `COFFERED CLG${height}`;
  }
}

const reported = new Set<string>();

function forRooms(app: App, level: Level, fn: (r: ResolvedCeiling) => void): void {
  for (const room of app.store.rooms(level.id)) {
    try {
      fn(resolveCeiling(app, room));
    } catch (err) {
      // Report each failure once; the plan keeps drawing the other rooms.
      const key = `${room.id}:${err instanceof Error ? err.message : String(err)}`;
      if (reported.has(key)) continue;
      reported.add(key);
      console.error(`Ceiling of room ${room.id} failed to draw`, err);
    }
  }
}

registerDrawer({
  id: 'ceiling-lines',
  order: 12,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    d.with({ layer: 'ceiling-lines', ref: null }, () =>
      forRooms(app, level, (r) => {
        if (r.type === 'tray') drawTray(d, r);
        else if (r.type === 'coffered') drawCoffers(d, r);
        else if (r.type === 'vaulted' || r.type === 'cathedral') drawVault(d, r);
      }),
    );
  },
});

registerDrawer({
  id: 'ceiling-notes',
  order: 86,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    d.with({ layer: 'ceiling-lines', ref: null }, () =>
      forRooms(app, level, (r) => {
        if (r.room.area < 144 * 4) return;
        const note = ceilingNote(r, level);
        if (!note) return;
        const p = labelPoint(r.room.inner);
        d.text({ x: p.x, y: p.y + 16 }, note, { size: 5.5, italic: true, color: NOTE });
      }),
    );
  },
});
