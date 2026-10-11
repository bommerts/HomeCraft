// The 'stair' entity: selection, move/rotate/copy/paste, edit handles
// (rotate, run length, width), the selection overlay (dimensions and the
// rise/run summary), the property panel, and snap points.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, registerSnapPoints, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatAngle, formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { findStair, stairInfo, stairsOf, stairsOn, treadForRun, type StairInfo } from './heights';
import { dirToPlan, layoutBounds, pathLength, toLocal, toPlan, treadsOf, walklineRadius } from './layout';
import { SLOT_LABELS, stairSlots, type StairSlot } from './materials';
import {
  RAIL_STYLE_LABELS,
  RAMP_MAX_RISE,
  TYPE_LABELS,
  clampStair,
  hasTreads,
  isArc,
  isTurning,
  minRisers,
  splitOf,
  stairDefaults,
  type RailStyle,
  type Stair,
  type StairType,
  type StringerStyle,
} from './model';

const normAngle = (a: number): number => {
  const t = Math.PI * 2;
  const r = ((a % t) + t) % t;
  return Math.abs(r - t) < 1e-9 ? 0 : Math.round(r * 1e9) / 1e9;
};
const round3 = (n: number): number => Math.round(n * 1000) / 1000;

function overridesOf(d: PlanData, id: string): Record<string, string> {
  const prefix = `${id}:`;
  const out: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) if (k.startsWith(prefix)) out[k.slice(prefix.length)] = m;
  return out;
}

/** Plan bounding-box centre of a stair. */
export function stairCenter(info: StairInfo): Vec2 {
  const b = layoutBounds(info.L);
  return toPlan(info.f, { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
}

/** Rotation whose "up" (fwd) direction is the plan vector v. */
export const rotationOf = (v: Vec2): number => normAngle(Math.atan2(v.x, -v.y));

/** Make the stair climb the other way over the same footprint (inside a commit). */
export function reverseStair(d: PlanData, s: Stair): void {
  const info = stairInfo(d, s);
  const { L, f } = info;
  if (s.type === 'landing') return;
  if (isArc(s)) {
    const arc = L.arc;
    if (!arc) return;
    const end = arc.a0 + arc.sign * arc.m * arc.da;
    const radial = dirToPlan(f, { x: Math.cos(end), y: Math.sin(end) });
    // The new start radial points the other way from the centre than the old one did.
    const turn = s.turn === 'left' ? 'right' : 'left';
    const right = turn === 'right' ? scale(radial, -1) : radial;
    s.rotation = normAngle(Math.atan2(right.y, right.x));
    s.turn = turn;
    return;
  }
  const topMid = toPlan(f, scale(add(L.top[0], L.top[1]), 0.5));
  const last = L.pieces[L.pieces.length - 1];
  const dirLocal = last.kind === 'flight' ? last.dir : { x: 0, y: 1 };
  const fwd = scale(dirToPlan(f, dirLocal), -1);
  if (s.type === 'l' || s.type === 'u' || s.type === 'winder') {
    const split = splitOf(s, L.n);
    s.split = s.type === 'winder' ? L.n - split - 2 : L.n - split;
    s.turn = s.turn === 'left' ? 'right' : 'left';
  }
  s.x = round3(topMid.x);
  s.y = round3(topMid.y);
  s.rotation = rotationOf(fwd);
}

/** Change a stair's shape, keeping its footprint centred where it was (inside a commit). */
export function convertStair(d: PlanData, s: Stair, type: StairType): void {
  if (type === s.type) return;
  const before = stairCenter(stairInfo(d, s));
  s.type = type;
  if (type === 'spiral') {
    s.innerRadius = 2.25;
    s.width = Math.min(s.width, 30);
    s.treadAngle ??= 30;
    s.nosing = 0;
  } else if (type === 'curved') {
    if (!s.innerRadius || s.innerRadius < 12) s.innerRadius = 48;
  }
  if (isTurning(s)) s.turn ??= 'right';
  if (type === 'u') s.gap ??= 4;
  if (s.risers !== undefined && s.risers < minRisers(type)) delete s.risers;
  delete s.split;
  const after = stairCenter(stairInfo(d, s));
  s.x = round3(s.x + before.x - after.x);
  s.y = round3(s.y + before.y - after.y);
}

// ---------------------------------------------------------------------------
// Entity

interface StairClip {
  stair: Stair;
  materials: Record<string, string>;
}

registerEntityType({
  id: 'stair',
  title: (app, id) => {
    const s = findStair(app.store.data, id);
    return s ? TYPE_LABELS[s.type] : 'Stair';
  },
  exists: (app, id) => !!findStair(app.store.data, id),
  levelOf: (app, id) => findStair(app.store.data, id)?.levelId,
  remove(d, id) {
    d.stairs = stairsOf(d).filter((s) => s.id !== id);
    for (const k of Object.keys(d.materials)) if (k.startsWith(`${id}:`)) delete d.materials[k];
  },
  translate(d, id, delta) {
    const s = findStair(d, id);
    if (!s) return;
    s.x = round3(s.x + delta.x);
    s.y = round3(s.y + delta.y);
  },
  rotate(d, id, angle, about) {
    const s = findStair(d, id);
    if (!s) return;
    const c = Math.cos(angle);
    const n = Math.sin(angle);
    const x = s.x - about.x;
    const y = s.y - about.y;
    s.x = round3(about.x + x * c - y * n);
    s.y = round3(about.y + x * n + y * c);
    s.rotation = normAngle(s.rotation + angle);
  },
  copy(app, id): StairClip | null {
    const s = findStair(app.store.data, id);
    return s ? { stair: clone(s), materials: overridesOf(app.store.data, id) } : null;
  },
  paste(d, data, levelId, delta) {
    const clip = data as StairClip;
    if (!clip?.stair) return null;
    const id = newId('st');
    const s: Stair = { ...clone(clip.stair), id, levelId, x: round3(clip.stair.x + delta.x), y: round3(clip.stair.y + delta.y) };
    if (!Array.isArray(d.stairs)) d.stairs = [];
    d.stairs.push(s);
    for (const [slot, m] of Object.entries(clip.materials ?? {})) d.materials[`${id}:${slot}`] = m;
    return id;
  },
  handles(app, id) {
    const s = findStair(app.store.data, id);
    if (!s) return [];
    return stairHandles(app, s);
  },
  overlay(app, id, d) {
    const s = findStair(app.store.data, id);
    if (s) stairOverlay(app, d, stairInfo(app.store.data, s));
  },
});

// ---------------------------------------------------------------------------
// Handles

function edit(app: App, id: string, fn: (s: Stair, d: PlanData) => void): void {
  const s = findStair(app.store.data, id);
  if (!s) return;
  fn(s, app.store.data);
  clampStair(s);
}

function stairHandles(app: App, s: Stair): Handle[] {
  const d = app.store.data;
  const info = stairInfo(d, s);
  const { L, f } = info;
  const out: Handle[] = [];
  const b = layoutBounds(L);
  const id = s.id;
  // Rotate: in front of the stair's start.
  const rotAt = toPlan(f, { x: (b.minX + b.maxX) / 2, y: b.minY - 24 });
  out.push({
    p: rotAt,
    kind: 'rotate',
    cursor: 'grab',
    drag(a, start) {
      const s0 = findStair(a.store.data, id)!;
      const x0 = s0.x;
      const y0 = s0.y;
      const r0 = s0.rotation;
      const c = stairCenter(stairInfo(a.store.data, s0));
      const ang0 = Math.atan2(start.y - c.y, start.x - c.x);
      return {
        move(p, e) {
          let da = Math.atan2(p.y - c.y, p.x - c.x) - ang0;
          if (!e.shift) da = Math.round(da / (Math.PI / 12)) * (Math.PI / 12);
          edit(a, id, (x) => {
            const cs = Math.cos(da);
            const sn = Math.sin(da);
            x.x = round3(c.x + (x0 - c.x) * cs - (y0 - c.y) * sn);
            x.y = round3(c.y + (x0 - c.x) * sn + (y0 - c.y) * cs);
            x.rotation = normAngle(r0 + da);
          });
        },
      };
    },
  });
  // Run length.
  if (s.type === 'straight' || s.type === 'ramp') {
    const top = toPlan(f, { x: 0, y: L.top[0].y });
    out.push({
      p: top,
      kind: 'edge',
      cursor: 'move',
      drag(a) {
        return {
          move(p) {
            edit(a, id, (x, dd) => {
              const run = Math.max(12, Math.round(toLocal(f, p).y));
              if (x.type === 'ramp') x.length = run;
              else x.tread = treadForRun(dd, x, stairInfo(dd, x).h.rise, run);
            });
          },
        };
      },
    });
  } else if (s.type === 'l' || s.type === 'winder') {
    const mid = scale(add(L.top[0], L.top[1]), 0.5);
    const last = L.pieces[L.pieces.length - 1];
    const m2 = last.kind === 'flight' ? last.m : 0;
    if (m2 > 0) {
      out.push({
        p: toPlan(f, mid),
        kind: 'edge',
        cursor: 'move',
        drag(a) {
          return {
            move(p) {
              edit(a, id, (x) => {
                const q = toLocal(f, p);
                const t = (Math.abs(q.x) - x.width / 2) / m2;
                x.tread = Math.round(Math.max(6, Math.min(20, t)) * 16) / 16;
              });
            },
          };
        },
      });
    }
  } else if (s.type === 'u') {
    const first = L.pieces[0];
    const m1 = first.kind === 'flight' ? first.m : 0;
    if (m1 > 0) {
      out.push({
        p: toPlan(f, { x: 0, y: b.maxY }),
        kind: 'edge',
        cursor: 'move',
        drag(a) {
          return {
            move(p) {
              edit(a, id, (x) => {
                const t = (toLocal(f, p).y - x.width) / m1;
                x.tread = Math.round(Math.max(6, Math.min(20, t)) * 16) / 16;
              });
            },
          };
        },
      });
    }
  }
  // Width.
  if (s.type === 'landing') {
    const len = s.length ?? s.width;
    out.push({
      p: toPlan(f, { x: s.width / 2, y: len / 2 }),
      kind: 'corner',
      cursor: 'nwse-resize',
      drag(a) {
        const s0 = findStair(a.store.data, id)!;
        const fixed = toPlan(f, { x: -s0.width / 2, y: -(s0.length ?? s0.width) / 2 });
        return {
          move(p) {
            edit(a, id, (x) => {
              const q = toLocal(f, p);
              const o = toLocal(f, fixed);
              const w = Math.max(12, Math.round(q.x - o.x));
              const l = Math.max(12, Math.round(q.y - o.y));
              x.width = w;
              x.length = l;
              const c = toPlan(f, { x: o.x + w / 2, y: o.y + l / 2 });
              x.x = round3(c.x);
              x.y = round3(c.y);
            });
          },
        };
      },
    });
  } else if (isArc(s) && L.arc) {
    const r1 = L.arc.r1;
    const at = { x: r1 * Math.cos(L.arc.a0), y: r1 * Math.sin(L.arc.a0) };
    out.push({
      p: toPlan(f, at),
      kind: 'edge',
      cursor: 'ew-resize',
      drag(a) {
        return {
          move(p) {
            edit(a, id, (x) => {
              const q = toLocal(f, p);
              x.width = Math.max(12, Math.round(Math.hypot(q.x, q.y) - (x.innerRadius ?? 0)));
            });
          },
        };
      },
    });
  } else {
    const first = L.pieces[0];
    // A quarter of the way up, clear of the run dimension's label.
    const runY = first.kind === 'flight' ? first.len / 4 : 12;
    const side = s.turn === 'left' && s.type !== 'straight' && s.type !== 'ramp' ? -1 : 1;
    out.push({
      p: toPlan(f, { x: (side * s.width) / 2, y: runY }),
      kind: 'edge',
      cursor: 'ew-resize',
      drag(a) {
        const s0 = findStair(a.store.data, id)!;
        const w0 = s0.width;
        const x0 = s0.x;
        const y0 = s0.y;
        return {
          move(p) {
            edit(a, id, (x) => {
              const q = toLocal(f, p);
              const w = Math.max(18, Math.round(side * q.x + w0 / 2));
              x.width = w;
              const shift = dirToPlan(f, { x: (side * (w - w0)) / 2, y: 0 });
              x.x = round3(x0 + shift.x);
              x.y = round3(y0 + shift.y);
            });
          },
        };
      },
    });
  }
  return out;
}

// ---------------------------------------------------------------------------
// Overlay

/** A dimension along a-b placed on the side away from `away`. */
function dimOutside(app: App, d: DrawingBuilder, a: Vec2, b: Vec2, away: Vec2): void {
  const u = sub(b, a);
  const n = { x: -u.y, y: u.x };
  if (dot(sub(away, a), n) > 0) lengthDimension(app, d, b, a, 0);
  else lengthDimension(app, d, a, b, 0);
}

export function riserSummary(info: StairInfo): string {
  const { s, L } = info;
  if (s.type === 'landing') return `Height ${formatLength(L.rise)}`;
  if (s.type === 'ramp') return `Rise ${formatLength(L.rise)} · slope 1:${(L.t / Math.max(L.rise, 0.01)).toFixed(1)}`;
  const treads = treadsOf(L);
  const run = isArc(s) ? `${formatLength(L.t)} at walkline` : formatLength(L.t);
  return `${L.n} risers @ ${formatLength(L.rH)} · ${treads} treads @ ${run}`;
}

function stairOverlay(app: App, d: DrawingBuilder, info: StairInfo): void {
  const { L, f } = info;
  const b = layoutBounds(L);
  const c = toPlan(f, { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
  const corner = (x: number, y: number): Vec2 => toPlan(f, { x, y });
  // Width across the front, run (depth) along the right.
  dimOutside(app, d, corner(b.minX, b.minY), corner(b.maxX, b.minY), c);
  dimOutside(app, d, corner(b.maxX, b.minY), corner(b.maxX, b.maxY), c);
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  // Under the stair on screen, clear of the dimensions and the rotate handle.
  const corners = [corner(b.minX, b.minY), corner(b.maxX, b.minY), corner(b.maxX, b.maxY), corner(b.minX, b.maxY)];
  const maxY = Math.max(...corners.map((p) => p.y));
  const cx = (Math.min(...corners.map((p) => p.x)) + Math.max(...corners.map((p) => p.x))) / 2;
  const rot = toPlan(f, { x: (b.minX + b.maxX) / 2, y: b.minY - 24 });
  const at = { x: cx, y: Math.max(maxY + 30 * px, rot.y + 24 * px) };
  d.text(at, riserSummary(info), { px: 11, color: '#2f7de1', bold: true, bg: 'rgba(255,255,255,0.92)' });
}

// ---------------------------------------------------------------------------
// Properties

const SHAPES: { value: StairType; label: string }[] = [
  { value: 'straight', label: 'Straight' },
  { value: 'l', label: 'L-shaped (landing)' },
  { value: 'winder', label: 'L-shaped (winders)' },
  { value: 'u', label: 'U-shaped' },
  { value: 'spiral', label: 'Spiral' },
  { value: 'curved', label: 'Curved' },
];

function materialFields(app: App, s: Stair, slots: StairSlot[]): Field[] {
  return slots.map((slot) => {
    const key = `${s.id}:${slot}`;
    return {
      kind: 'material' as const,
      label: SLOT_LABELS[slot],
      value: app.store.data.materials[key] ?? null,
      set: (m: string | null) =>
        app.store.commit((d) => {
          if (m) d.materials[key] = m;
          else delete d.materials[key];
        }),
    };
  });
}

function stairSections(app: App, s: Stair): PropSection[] {
  const d0 = app.store.data;
  const info = stairInfo(d0, s);
  const { L, h } = info;
  const def = stairDefaults(d0);
  const id = s.id;
  const commit = (fn: (x: Stair, d: PlanData) => void): void =>
    app.store.commit((d) => {
      const x = findStair(d, id);
      if (!x) return;
      fn(x, d);
      clampStair(x);
    });
  const sections: PropSection[] = [];
  const general: Field[] = [];

  // ----- General
  if (s.type === 'landing') {
    general.push(
      { kind: 'length', label: 'Width', value: s.width, min: 12, set: (v) => commit((x) => (x.width = v)) },
      { kind: 'length', label: 'Depth', value: s.length ?? s.width, min: 12, set: (v) => commit((x) => (x.length = v)) },
      { kind: 'checkbox', label: 'Automatic height (mid-floor)', value: s.rise === undefined, set: (on) => commit((x) => (on ? delete x.rise : (x.rise = L.rise))) },
      { kind: 'length', label: 'Height', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) },
    );
  } else if (s.type === 'ramp') {
    general.push(
      { kind: 'length', label: 'Width', value: s.width, min: 12, set: (v) => commit((x) => (x.width = v)) },
      { kind: 'length', label: 'Length', value: L.t, min: 12, set: (v) => commit((x) => (x.length = v)) },
      {
        kind: 'checkbox',
        label: `Automatic rise (1:12, max ${formatLength(RAMP_MAX_RISE)})`,
        value: s.rise === undefined,
        set: (on) => commit((x) => (on ? delete x.rise : (x.rise = L.rise))),
      },
      { kind: 'length', label: 'Total rise', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) },
      { kind: 'info', label: 'Slope', value: `1:${(L.t / Math.max(L.rise, 0.01)).toFixed(1)} (${formatAngle((Math.atan2(L.rise, L.t) * 180) / Math.PI)})` },
    );
  } else {
    general.push({
      kind: 'select',
      label: 'Shape',
      value: s.type,
      options: SHAPES,
      set: (v) => commit((x, d) => convertStair(d, x, v as StairType)),
    });
    if (s.type === 'spiral') {
      const r0 = s.innerRadius ?? 2.25;
      general.push(
        { kind: 'length', label: 'Diameter', value: 2 * (r0 + s.width), min: 36, set: (v) => commit((x) => (x.width = v / 2 - (x.innerRadius ?? 2.25))) },
        { kind: 'number', label: 'Turn per tread', value: s.treadAngle ?? 30, min: 10, max: 60, step: 1, unit: '°', set: (v) => commit((x) => (x.treadAngle = v)) },
      );
    } else {
      general.push({ kind: 'length', label: 'Width', value: s.width, min: 12, set: (v) => commit((x) => (x.width = v)) });
      general.push({ kind: 'length', label: s.type === 'curved' ? 'Tread depth (walkline)' : 'Tread depth', value: L.t, min: 4, set: (v) => commit((x) => (x.tread = v)) });
    }
    general.push({ kind: 'length', label: 'Nosing', value: s.nosing, min: 0, max: 3, set: (v) => commit((x) => (x.nosing = v)) });
    general.push(
      { kind: 'info', label: 'Risers', value: `${L.n} @ ${formatLength(L.rH)}` },
      { kind: 'info', label: 'Treads', value: `${treadsOf(L)} @ ${formatLength(L.t)}` },
      { kind: 'checkbox', label: 'Best-fit riser count', value: s.risers === undefined, set: (on) => commit((x) => (on ? delete x.risers : (x.risers = L.n))) },
      { kind: 'number', label: 'Number of risers', value: L.n, min: minRisers(s.type), max: 80, step: 1, set: (v) => commit((x) => (x.risers = Math.round(v))) },
      { kind: 'checkbox', label: 'Automatic total rise', value: s.rise === undefined, set: (on) => commit((x) => (on ? delete x.rise : (x.rise = L.rise))) },
      { kind: 'length', label: 'Total rise', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) },
    );
    if (s.type === 'l' || s.type === 'u' || s.type === 'winder') {
      const hi = s.type === 'winder' ? L.n - 3 : L.n - 1;
      general.push({
        kind: 'number',
        label: s.type === 'winder' ? 'Risers before winders' : 'Risers to landing',
        value: splitOf(s, L.n),
        min: 1,
        max: hi,
        step: 1,
        set: (v) => commit((x) => (x.split = Math.round(v))),
      });
    }
    if (s.type === 'u') general.push({ kind: 'length', label: 'Gap between flights', value: s.gap ?? 4, min: 0, set: (v) => commit((x) => (x.gap = v)) });
    if (s.type === 'curved') general.push({ kind: 'length', label: 'Inner radius', value: s.innerRadius ?? 48, min: 6, set: (v) => commit((x) => (x.innerRadius = v)) });
    if (isTurning(s)) {
      general.push({
        kind: 'select',
        label: 'Turns',
        value: s.turn ?? 'right',
        options: [
          { value: 'right', label: 'Right (clockwise going up)' },
          { value: 'left', label: 'Left (counter-clockwise)' },
        ],
        set: (v) => commit((x) => (x.turn = v === 'left' ? 'left' : 'right')),
      });
    }
    const angle = (Math.atan2(L.rH, Math.max(L.t, 0.01)) * 180) / Math.PI;
    general.push({ kind: 'info', label: 'Rise angle', value: formatAngle(angle) });
    general.push({ kind: 'info', label: 'Total run', value: formatLength(pathLength(L)) });
    if (isArc(s)) general.push({ kind: 'info', label: 'Walkline radius', value: formatLength(walklineRadius(s)) });
  }
  const startsOn = h.baseLanding ? `Landing (${formatLength(h.base - h.floor)} up)` : 'Floor';
  const endsOn =
    s.type === 'landing'
      ? ''
      : h.topLanding
        ? 'Landing'
        : s.rise !== undefined
          ? 'Custom height'
          : h.reachesAbove && h.above
            ? h.above.name
            : s.type === 'ramp'
              ? 'Ramp height'
              : 'Next floor height (no floor above)';
  general.push({ kind: 'info', label: 'Starts on', value: startsOn });
  if (endsOn) general.push({ kind: 'info', label: 'Rises to', value: endsOn });
  if (hasTreads(s) && L.rH > def.maxRiser + 1e-6 && s.type !== 'spiral') general.push({ kind: 'info', label: 'Warning', value: `Risers exceed ${formatLength(def.maxRiser)}` });
  sections.push({ title: TYPE_LABELS[s.type], order: 0, fields: general });

  // ----- Style and materials
  const style: Field[] = [];
  if (hasTreads(s)) {
    style.push({ kind: 'checkbox', label: 'Open risers', value: !!s.openRisers, set: (on) => commit((x) => (on ? (x.openRisers = true) : delete x.openRisers)) });
    if (s.type !== 'spiral') {
      style.push({
        kind: 'select',
        label: 'Stringers',
        value: s.stringers ?? 'closed',
        options: [
          { value: 'closed', label: 'Closed (skirt boards)' },
          { value: 'open', label: 'Open (cut stringers)' },
          { value: 'center', label: 'Centre beam (mono)' },
        ],
        set: (v) => commit((x) => (x.stringers = v as StringerStyle)),
      });
    }
  }
  style.push(...materialFields(app, s, stairSlots(s)));
  sections.push({ title: 'Style and Materials', order: 10, fields: style });

  // ----- Railings
  const rails: Field[] = [];
  if (s.type === 'landing') {
    rails.push({ kind: 'checkbox', label: 'Railings on open sides', value: !!s.railLeft, set: (on) => commit((x) => (x.railLeft = on)) });
  } else if (s.type === 'spiral') {
    rails.push({
      kind: 'checkbox',
      label: 'Outer railing',
      value: s.railLeft !== false || s.railRight !== false,
      set: (on) =>
        commit((x) => {
          x.railLeft = on;
          x.railRight = on;
        }),
    });
  } else {
    rails.push(
      { kind: 'checkbox', label: 'Left railing', value: s.railLeft !== false, set: (on) => commit((x) => (x.railLeft = on)) },
      { kind: 'checkbox', label: 'Right railing', value: s.railRight !== false, set: (on) => commit((x) => (x.railRight = on)) },
    );
  }
  rails.push(
    {
      kind: 'select',
      label: 'Style',
      value: s.railStyle ?? def.railStyle,
      options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
      set: (v) => commit((x) => (x.railStyle = v as RailStyle)),
    },
    { kind: 'length', label: s.type === 'landing' ? 'Guard height' : 'Handrail height', value: s.railHeight ?? def.railHeight, min: 24, max: 60, set: (v) => commit((x) => (x.railHeight = v)) },
  );
  sections.push({ title: 'Railings', order: 20, fields: rails });

  // ----- Plan display
  if (s.type !== 'landing') {
    sections.push({
      title: 'Plan Display and Stairwell',
      order: 30,
      collapsed: true,
      fields: [
        { kind: 'checkbox', label: 'Show on floor above (DN)', value: s.displayAbove !== false, set: (on) => commit((x) => (on ? delete x.displayAbove : (x.displayAbove = false))) },
        { kind: 'checkbox', label: 'Break line', value: s.breakline !== false, set: (on) => commit((x) => (on ? delete x.breakline : (x.breakline = false))) },
        {
          kind: 'checkbox',
          label: 'Auto stairwell in floor above',
          value: s.autoStairwell !== false,
          set: (on) => commit((x) => (on ? delete x.autoStairwell : (x.autoStairwell = false))),
        },
      ],
    });
  } else {
    sections.push({
      title: 'Stairwell',
      order: 30,
      collapsed: true,
      fields: [{ kind: 'checkbox', label: 'Open the floor above if headroom is short', value: s.autoStairwell !== false, set: (on) => commit((x) => (on ? delete x.autoStairwell : (x.autoStairwell = false))) }],
    });
  }

  // ----- Actions
  const actions: Field[] = [];
  if (s.type !== 'landing') actions.push({ kind: 'button', label: 'Reverse direction', run: () => commit((x, d) => reverseStair(d, x)) });
  actions.push(
    { kind: 'button', label: 'Rotate 90°', run: () => app.editor.rotateSelection(Math.PI / 2) },
    { kind: 'button', label: `Delete ${TYPE_LABELS[s.type].toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() },
  );
  sections.push({ title: 'Actions', order: 40, fields: actions });
  return sections;
}

registerProps({
  id: 'stair',
  type: 'stair',
  order: 0,
  sections(app, ref) {
    const s = findStair(app.store.data, ref.id);
    return s ? stairSections(app, s) : null;
  },
});

// ---------------------------------------------------------------------------
// Snap points: stair ends and landing corners / edge midpoints.

registerSnapPoints({
  id: 'stairs',
  points(app, levelId) {
    const out: Vec2[] = [];
    const d = app.store.data;
    for (const s of stairsOn(d, levelId)) {
      const info = stairInfo(d, s);
      const { L, f } = info;
      if (s.type === 'landing') {
        const len = s.length ?? s.width;
        const w = s.width;
        for (const p of [
          { x: -w / 2, y: -len / 2 },
          { x: w / 2, y: -len / 2 },
          { x: w / 2, y: len / 2 },
          { x: -w / 2, y: len / 2 },
          { x: 0, y: -len / 2 },
          { x: 0, y: len / 2 },
          { x: -w / 2, y: 0 },
          { x: w / 2, y: 0 },
        ])
          out.push(toPlan(f, p));
        continue;
      }
      for (const [a, b] of [L.bottom, L.top]) {
        out.push(toPlan(f, a), toPlan(f, b), toPlan(f, scale(add(a, b), 0.5)));
      }
    }
    return out.filter((p, i) => out.findIndex((q) => dist(p, q) < 0.01) === i);
  },
});
