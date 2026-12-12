// The Staircase / Ramp / Landing Specification [M p.802-818]: property
// sections grouped into Chief's panels (General with the staircase
// information, Advanced Options and the sections table; Style; Stringers;
// Plan Display; Railing with per-section railings; Newels/Balusters; Rails;
// Materials). The same sections fill the Object Properties side window.

import type { App } from '../../core/app';
import { add, scale, type Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { registerProps, type Field, type PropSection } from '../../core/registry';
import { formatDialogLength, parseDialogLength } from '../../core/ui/fields';
import { formatAngle, formatLength } from '../../core/units';
import { autoStairwellProblem, runAutoStairwell } from './autostairwell';
import { LANDING_EDGE_LABELS, landingRailed, openLandingEdges } from './build3d';
import { convertStair, reverseStair } from './entity';
import { findStair, riseRunIssues, stairInfo, type StairInfo } from './heights';
import { breakDistance, pathLength, toPlan, treadsOf, type FlightPiece } from './layout';
import { SLOT_LABELS, stairSlots, type StairSlot } from './materials';
import {
  BALUSTER_WIDTH,
  HANDRAIL_HEIGHT,
  HANDRAIL_WIDTH,
  NEWEL_WIDTH,
  RAIL_STYLE_LABELS,
  RAMP_MAX_RISE,
  STRINGER_ABOVE,
  STRINGER_BELOW,
  TYPE_LABELS,
  WALKLINE,
  bestFitRisers,
  clampStair,
  hasTreads,
  isArc,
  isTurning,
  minRisers,
  splitOf,
  stairDefaults,
  type BreakDisplay,
  type RailEdgeMode,
  type RailStyle,
  type Stair,
  type StairType,
  type StringerStyle,
} from './model';
import { stairRails } from './railsides';

const SHAPES: { value: StairType; label: string }[] = [
  { value: 'straight', label: 'Straight' },
  { value: 'l', label: 'L-shaped (landing)' },
  { value: 'winder', label: 'L-shaped (winders)' },
  { value: 'u', label: 'U-shaped' },
  { value: 'spiral', label: 'Spiral' },
  { value: 'curved', label: 'Curved' },
];

/** Lock Top / Lock Bottom: which end stays put when an edit changes the stair's length (an action, kept for the session). */
let lockEnd: 'bottom' | 'top' = 'bottom';

// ---------------------------------------------------------------------------
// Staircase information

/** The best fit riser count and height for a stair's rise (Chief: closest to 6 3/4"). */
export function bestFit(d: PlanData, info: StairInfo): { n: number; riser: number } {
  const def = stairDefaults(d);
  const n = bestFitRisers(info.L.rise, def.targetRiser, def.maxRiser);
  return { n: Math.max(minRisers(info.s.type, info.s.splitLanding), n), riser: info.L.rise / Math.max(1, n) };
}

/** Chief's first comment: does the stair reach the next level, and is it steeper or shallower than the best fit? */
export function reachComment(d: PlanData, info: StairInfo): string {
  const { s, h, L } = info;
  if (s.bottom !== undefined) return 'Start and end heights are set manually.';
  let reach: string;
  if (h.down) reach = 'Stairs go down from this floor.';
  else if (h.topLanding) reach = 'Stairs reach the landing.';
  else if (h.reachesAbove) reach = 'Stairs reach the next level.';
  else if (s.rise !== undefined) reach = 'Stairs rise to a custom height.';
  else reach = 'Stairs do not reach the next level.';
  const best = bestFit(d, info);
  if (L.n === best.n) return reach;
  return `${reach} The rise angle is ${L.n < best.n ? 'steeper' : 'more shallow'} than the Best Fit.`;
}

/** Problems with the rise and run (risers too high, treads too shallow). */
export function stairWarnings(d: PlanData, info: StairInfo): string[] {
  const { L } = info;
  const def = stairDefaults(d);
  const issues = riseRunIssues(d, info);
  const out: string[] = [];
  if (issues.riser) out.push(`Risers of ${formatLength(L.rH)} are over the ${formatLength(def.maxRiser)} maximum.`);
  if (issues.tread) out.push(`Treads of ${formatLength(L.t)} are under the ${formatLength(def.minTread)} minimum.`);
  return out;
}

function note(text: string, kind: '' | 'muted' | 'warn' = ''): Field {
  return {
    kind: 'custom',
    render(el) {
      const div = document.createElement('div');
      div.className = `stair-note${kind ? ` ${kind}` : ''}`;
      div.textContent = text;
      el.append(div);
    },
  };
}

// ---------------------------------------------------------------------------
// Sections (Chief: stair sections and landings, one line each)

export interface SectionRow {
  label: string;
  kind: 'flight' | 'landing' | 'winders' | 'arc' | 'ramp';
  /** 1 or 2: the flight's place (flights only). */
  flight?: number;
  length: number;
  width: number;
  tread?: number;
  treads?: number;
  bottom: number;
  top: number;
  riser?: number;
  radius?: number;
}

export function sectionRows(info: StairInfo): SectionRow[] {
  const { s, L, h } = info;
  const base = h.base;
  const rows: SectionRow[] = [];
  if (s.type === 'ramp') {
    rows.push({ label: '1', kind: 'ramp', length: L.t, width: s.width, bottom: base, top: base + L.rise });
    return rows;
  }
  if (L.arc) {
    rows.push({
      label: '1',
      kind: 'arc',
      flight: 1,
      length: treadsOf(L) * L.t,
      width: s.width,
      tread: L.t,
      treads: treadsOf(L),
      bottom: base,
      top: base + L.rise,
      riser: L.rH,
      radius: s.innerRadius,
    });
    return rows;
  }
  let flightNo = 0;
  let winders: SectionRow | null = null;
  L.pieces.forEach((p) => {
    if (p.kind === 'flight') {
      flightNo += 1;
      rows.push({
        label: String(flightNo),
        kind: 'flight',
        flight: flightNo,
        length: p.len,
        width: p.width,
        tread: p.t,
        treads: p.m,
        bottom: base + p.j0 * L.rH,
        top: base + (p.j0 + p.m + 1) * L.rH,
        riser: L.rH,
      });
      return;
    }
    if (p.landing) {
      const xs = p.poly.map((q) => q.x);
      const ys = p.poly.map((q) => q.y);
      const dx = Math.max(...xs) - Math.min(...xs);
      const dy = Math.max(...ys) - Math.min(...ys);
      const top = base + (p.j + 1) * L.rH;
      rows.push({ label: 'Landing', kind: 'landing', length: Math.max(dx, dy), width: Math.min(dx, dy), bottom: top, top });
      return;
    }
    if (!winders) {
      winders = { label: 'Winders', kind: 'winders', length: 0, width: s.width, treads: 0, bottom: base + p.j * L.rH, top: 0, riser: L.rH };
      rows.push(winders);
    }
    winders.treads = (winders.treads ?? 0) + 1;
    winders.top = base + (p.j + 2) * L.rH;
  });
  return rows;
}

/** Risers a multi-flight stair has beyond its two flights' treads. */
function extraRisers(s: Stair): number {
  if (s.type === 'winder') return 4;
  if (s.type === 'u' && s.splitLanding) return 3;
  if (s.type === 'l' || s.type === 'u') return 2;
  return 1;
}

/** Give flight `flight` k treads (inside a commit). */
export function setFlightTreads(d: PlanData, x: Stair, flight: number, k: number): void {
  const L = stairInfo(d, x).L;
  const flights = L.pieces.filter((p): p is FlightPiece => p.kind === 'flight');
  k = Math.max(0, Math.round(k));
  if (flights.length < 2 || isArc(x)) {
    x.risers = Math.max(minRisers(x.type), k + 1);
  } else {
    const m1 = flight === 1 ? k : flights[0].m;
    const m2 = flight === 2 ? k : flights[1].m;
    x.split = m1 + 1;
    x.risers = Math.max(minRisers(x.type, x.splitLanding), m1 + m2 + extraRisers(x));
  }
  if (!x.treadLock) x.treadLock = 'count';
}

/** Make flight `flight` `len` long (inside a commit): Lock Tread Depth changes the treads, otherwise the tread depth. */
export function setFlightLength(d: PlanData, x: Stair, flight: number, len: number): void {
  const L = stairInfo(d, x).L;
  const flights = L.pieces.filter((p): p is FlightPiece => p.kind === 'flight');
  const f = flights[flight - 1];
  if (x.treadLock === 'depth' || !f || f.m <= 0) {
    setFlightTreads(d, x, flight, Math.max(1, Math.round(len / Math.max(1, x.tread))));
    x.treadLock = 'depth';
    return;
  }
  x.tread = Math.round((len / f.m) * 16) / 16;
}

// ---------------------------------------------------------------------------
// The sections table

function sectionsTable(app: App, info: StairInfo, commit: (fn: (x: Stair, d: PlanData) => void) => void): Field {
  const rows = sectionRows(info);
  const manual = info.s.bottom !== undefined;
  const arc = !!info.L.arc;
  return {
    kind: 'custom',
    render(el) {
      const wrap = document.createElement('div');
      wrap.className = 'stair-sections-wrap';
      const table = document.createElement('table');
      table.className = 'stair-sections';
      const cols = ['Section', 'Length', 'Width', 'Tread', 'Treads', 'Bottom', 'Top', 'Riser', ...(arc ? ['Radius'] : [])];
      const head = document.createElement('tr');
      for (const c of cols) {
        const th = document.createElement('th');
        th.textContent = c;
        head.append(th);
      }
      table.append(head);
      const def = stairDefaults(app.store.data);
      const cell = (tr: HTMLTableRowElement, text: string, cls = ''): void => {
        const td = document.createElement('td');
        td.textContent = text;
        if (cls) td.className = cls;
        tr.append(td);
      };
      const input = (tr: HTMLTableRowElement, value: number, kind: 'length' | 'count', apply: (v: number) => void, title: string, long = false): void => {
        const td = document.createElement('td');
        const inp = document.createElement('input');
        inp.title = title;
        if (kind === 'count') inp.className = 'count';
        else if (long) inp.className = 'long';
        const show = (): string => (kind === 'length' ? formatDialogLength(value) : String(Math.round(value)));
        inp.value = show();
        let reverting = false;
        const done = (): void => {
          if (reverting || inp.value === show()) return;
          const v = kind === 'length' ? parseDialogLength(inp.value) : Number(inp.value.trim());
          if (v === null || !Number.isFinite(v) || v <= 0) {
            inp.classList.add('bad');
            setTimeout(() => {
              inp.classList.remove('bad');
              inp.value = show();
            }, 600);
            return;
          }
          apply(v);
        };
        inp.addEventListener('keydown', (e) => {
          e.stopPropagation();
          if (e.key === 'Enter') {
            e.preventDefault();
            inp.blur();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            reverting = true;
            inp.value = show();
            inp.blur();
            reverting = false;
          }
        });
        inp.addEventListener('blur', done);
        td.append(inp);
        tr.append(td);
      };
      rows.forEach((r, i) => {
        const tr = document.createElement('tr');
        cell(tr, r.label);
        const first = i === 0;
        const last = i === rows.length - 1;
        if (r.kind === 'flight' || r.kind === 'arc') {
          const fl = r.flight ?? 1;
          if (r.kind === 'flight') input(tr, r.length, 'length', (v) => commit((x, d) => setFlightLength(d, x, fl, v)), 'Length (run) of this section', true);
          else cell(tr, formatLength(r.length), 'ro');
          input(tr, r.width, 'length', (v) => commit((x) => (x.width = v)), 'Width of the stair');
          input(tr, r.tread ?? 0, 'length', (v) => commit((x) => (x.tread = v)), 'Tread depth (run per tread)');
          input(tr, r.treads ?? 0, 'count', (v) => commit((x, d) => setFlightTreads(d, x, fl, v)), 'Number of treads in this section');
        } else if (r.kind === 'ramp') {
          input(tr, r.length, 'length', (v) => commit((x) => (x.length = v)), 'Length of the ramp', true);
          input(tr, r.width, 'length', (v) => commit((x) => (x.width = v)), 'Width of the ramp');
          cell(tr, '—', 'ro');
          cell(tr, '—', 'ro');
        } else {
          cell(tr, r.kind === 'landing' ? formatLength(r.length) : '—', 'ro');
          cell(tr, formatLength(r.width), 'ro');
          cell(tr, '—', 'ro');
          cell(tr, r.kind === 'winders' ? String(r.treads ?? 0) : '—', 'ro');
        }
        // Heights: editable at the ends when Automatic Heights is off.
        if (manual && first) input(tr, r.bottom, 'length', (v) => commit((x) => {
          const top = (x.bottom ?? v) + (x.rise ?? 0);
          x.bottom = v;
          x.rise = Math.max(1, top - v);
        }), 'Bottom height (from Floor 1 at 0)');
        else cell(tr, formatLength(r.bottom), manual ? 'ro' : '');
        if (manual && last) input(tr, r.top, 'length', (v) => commit((x) => (x.rise = Math.max(1, v - (x.bottom ?? 0)))), 'Top height (from Floor 1 at 0)');
        else cell(tr, formatLength(r.top), manual ? 'ro' : '');
        if (r.riser !== undefined && (r.kind === 'flight' || r.kind === 'arc')) {
          input(
            tr,
            r.riser,
            'length',
            (v) =>
              commit((x) => {
                const n = Math.max(minRisers(x.type, x.splitLanding), Math.round(info.L.rise / v));
                x.risers = n;
                if (!x.treadLock) x.treadLock = 'count';
              }),
            'Riser height (sets the number of risers)',
          );
          if (r.riser > def.maxRiser + 1e-6) tr.lastElementChild?.querySelector('input')?.classList.add('bad');
        } else cell(tr, r.riser !== undefined ? formatLength(r.riser) : '—', 'ro');
        if (arc) {
          if (r.radius !== undefined && info.s.type === 'curved') input(tr, r.radius, 'length', (v) => commit((x) => (x.innerRadius = v)), 'Inner radius');
          else cell(tr, '—', 'ro');
        }
        table.append(tr);
      });
      wrap.append(table);
      el.append(wrap);
    },
  };
}

// ---------------------------------------------------------------------------
// Sections of the specification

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

const RAIL_MODES = [
  { value: 'auto', label: 'Automatic' },
  { value: 'on', label: 'Has Railing' },
  { value: 'off', label: 'No Railing' },
];

function setEdgeMode(x: Stair, id: string, v: string): void {
  const edges = { ...(x.railEdges ?? {}) };
  if (v === 'on' || v === 'off') edges[id] = v as RailEdgeMode;
  else delete edges[id];
  if (Object.keys(edges).length) x.railEdges = edges;
  else delete x.railEdges;
}

export function stairSections(app: App, s: Stair): PropSection[] {
  const d0 = app.store.data;
  const info = stairInfo(d0, s);
  const { L, h } = info;
  const def = stairDefaults(d0);
  const id = s.id;
  const commit = (fn: (x: Stair, d: PlanData) => void): void =>
    app.store.commit((d) => {
      const x = findStair(d, id);
      if (!x) return;
      // Lock Top: keep the top of the stair where it was.
      const before = lockEnd === 'top' ? topMid(d, x) : null;
      fn(x, d);
      clampStair(x);
      if (before) {
        const after = topMid(d, x);
        x.x = Math.round((x.x + before.x - after.x) * 1000) / 1000;
        x.y = Math.round((x.y + before.y - after.y) * 1000) / 1000;
      }
    });
  const sections: PropSection[] = [];

  // ----- General
  const general: Field[] = [];
  const info1: Field[] = [];
  if (s.reconstructed) info1.push(note('Estimated from imported stair marks. Verify the steps and landing.', 'warn'));
  const advanced: Field[] = [];
  const shape: Field[] = [];
  if (s.type === 'landing') {
    general.push(
      { kind: 'length', label: 'Width', value: s.width, min: 12, set: (v) => commit((x) => (x.width = v)) },
      { kind: 'length', label: 'Depth', value: s.length ?? s.width, min: 12, set: (v) => commit((x) => (x.length = v)) },
      { kind: 'checkbox', label: 'Auto Adjust Height (mid-floor)', value: s.rise === undefined, set: (on) => commit((x) => (on ? delete x.rise : (x.rise = L.rise))) },
      { kind: 'length', label: 'Top Height', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) },
    );
    sections.push({ title: TYPE_LABELS[s.type], order: 0, panel: 'General', fields: general });
  } else if (s.type === 'ramp') {
    general.push(
      { kind: 'length', label: 'Width', value: s.width, min: 12, set: (v) => commit((x) => (x.width = v)) },
      { kind: 'length', label: 'Length', value: L.t, min: 12, set: (v) => commit((x) => (x.length = v)) },
      {
        kind: 'checkbox',
        label: `Automatic Heights (1:12, max ${formatLength(RAMP_MAX_RISE)})`,
        value: s.rise === undefined,
        set: (on) => commit((x) => (on ? delete x.rise : (x.rise = L.rise))),
      },
      { kind: 'length', label: 'Total rise', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) },
      { kind: 'info', label: 'Slope', value: `1:${(L.t / Math.max(L.rise, 0.01)).toFixed(1)} (${formatAngle((Math.atan2(L.rise, L.t) * 180) / Math.PI)})` },
    );
    if (s.down) general.push(note('Drawn going down from this floor (DN).', 'muted'));
    sections.push({ title: TYPE_LABELS[s.type], order: 0, panel: 'General', fields: general });
  } else {
    // Staircase Information.
    const best = bestFit(d0, info);
    info1.push(note(reachComment(d0, info)));
    if (s.bottom === undefined) {
      const to = h.down ? `down ${formatLength(L.rise)} from this floor` : `${formatLength(L.rise)} to ${h.topLanding ? 'the landing' : 'the next level'}`;
      info1.push(note(`Best fit riser height of ${formatLength(best.riser)} requires ${best.n} total risers to reach ${to}.`, 'muted'));
    }
    const landings = L.treads.filter((t) => t.landing).length;
    const sectionsN = L.pieces.filter((p) => p.kind === 'flight' && p.m > 0).length + (L.arc ? 1 : 0) + (s.type === 'winder' ? 1 : 0);
    info1.push(
      { kind: 'info', label: 'Sections · Landings · Risers', value: `${sectionsN} · ${landings} · ${L.n} @ ${formatLength(L.rH)}` },
      { kind: 'info', label: 'Treads', value: `${treadsOf(L)} @ ${formatLength(L.t)}${isArc(s) ? ' (walkline)' : ''}` },
      { kind: 'info', label: 'Rise Angle', value: formatAngle((Math.atan2(L.rH, Math.max(L.t, 0.01)) * 180) / Math.PI) },
      { kind: 'info', label: 'Total run', value: formatLength(pathLength(L)) },
    );
    for (const w of stairWarnings(d0, info)) info1.push(note(w, 'warn'));
    if (s.bottom === undefined && L.n !== best.n) {
      info1.push({
        kind: 'button',
        label: 'Make Best Fit',
        run: () =>
          commit((x) => {
            delete x.risers;
            if (x.treadLock === 'count') delete x.treadLock;
            delete x.split;
          }),
      });
    }
    sections.push({ title: 'Staircase Information', order: 0, panel: 'General', fields: info1 });

    // Advanced Options.
    advanced.push(
      {
        kind: 'select',
        label: 'Tread Depth',
        value: s.treadLock ?? 'auto',
        options: [
          { value: 'auto', label: 'Automatic Treads' },
          { value: 'depth', label: 'Lock Tread Depth' },
          { value: 'count', label: 'Lock Number of Treads' },
        ],
        set: (v) =>
          commit((x) => {
            if (v === 'depth') x.treadLock = 'depth';
            else if (v === 'count') {
              x.treadLock = 'count';
              x.risers = L.n;
            } else {
              delete x.treadLock;
              delete x.risers;
            }
          }),
      },
      {
        kind: 'checkbox',
        label: 'Automatic Heights',
        value: s.bottom === undefined,
        set: (on) =>
          commit((x) => {
            if (on) {
              delete x.bottom;
              delete x.rise;
            } else {
              x.bottom = Math.round(h.base * 1000) / 1000;
              x.rise = Math.round(L.rise * 1000) / 1000;
            }
          }),
      },
    );
    if (s.bottom !== undefined) {
      advanced.push(
        { kind: 'length', label: 'Bottom Height', value: h.base, set: (v) => commit((x) => {
          const top = (x.bottom ?? v) + (x.rise ?? 0);
          x.bottom = v;
          x.rise = Math.max(1, top - v);
        }) },
        { kind: 'length', label: 'Top Height', value: h.base + L.rise, set: (v) => commit((x) => (x.rise = Math.max(1, v - (x.bottom ?? 0)))) },
      );
    } else {
      advanced.push({
        kind: 'checkbox',
        label: 'Custom total rise',
        value: s.rise !== undefined,
        set: (on) => commit((x) => (on ? (x.rise = L.rise) : delete x.rise)),
      });
      if (s.rise !== undefined) advanced.push({ kind: 'length', label: 'Total rise', value: L.rise, min: 1, set: (v) => commit((x) => (x.rise = v)) });
    }
    advanced.push({
      kind: 'select',
      label: 'When the length changes',
      value: lockEnd,
      options: [
        { value: 'bottom', label: 'Lock Bottom' },
        { value: 'top', label: 'Lock Top' },
      ],
      set: (v) => {
        lockEnd = v === 'top' ? 'top' : 'bottom';
        app.ui.refreshPanels();
      },
    });
    sections.push({ title: 'Advanced Options', order: 1, panel: 'General', fields: advanced });
    sections.push({ title: 'Specifications', order: 2, panel: 'General', fields: [sectionsTable(app, info, commit)] });

    // Shape (ours: the shape tools as one setting).
    shape.push({ kind: 'select', label: 'Shape', value: s.type, options: SHAPES, set: (v) => commit((x, d) => convertStair(d, x, v as StairType)) });
    if (s.type === 'spiral') {
      const r0 = s.innerRadius ?? 2.25;
      shape.push(
        { kind: 'length', label: 'Diameter', value: 2 * (r0 + s.width), min: 36, set: (v) => commit((x) => (x.width = v / 2 - (x.innerRadius ?? 2.25))) },
        { kind: 'number', label: 'Turn per tread', value: s.treadAngle ?? 30, min: 10, max: 60, step: 1, unit: '°', set: (v) => commit((x) => (x.treadAngle = v)) },
      );
    }
    if (s.type === 'l' || s.type === 'u' || s.type === 'winder') {
      const hi = s.type === 'winder' ? L.n - 3 : s.type === 'u' && s.splitLanding ? L.n - 2 : L.n - 1;
      shape.push({
        kind: 'number',
        label: s.type === 'winder' ? 'Risers before winders' : 'Risers to landing',
        value: splitOf(s, L.n),
        min: 1,
        max: hi,
        step: 1,
        set: (v) => commit((x) => (x.split = Math.round(v))),
      });
    }
    if (s.type === 'u') {
      shape.push(
        { kind: 'length', label: 'Gap', value: s.gap ?? 4, min: 0, set: (v) => commit((x) => (x.gap = v)) },
        { kind: 'checkbox', label: 'Split Landing', value: !!s.splitLanding, set: (on) => commit((x) => (on ? (x.splitLanding = true) : delete x.splitLanding)) },
      );
    }
    if (isTurning(s) && s.type !== 'spiral') {
      shape.push({
        kind: 'select',
        label: 'Direction',
        value: s.turn ?? 'right',
        options: [
          { value: 'right', label: 'Clockwise' },
          { value: 'left', label: 'Counterclockwise' },
        ],
        set: (v) => commit((x) => (x.turn = v === 'left' ? 'left' : 'right')),
      });
    }
    const startsOn = h.baseLanding ? `Landing (${formatLength(h.base - h.floor)} up)` : h.down ? `${formatLength(L.rise)} below the floor` : 'Floor';
    shape.push({ kind: 'info', label: 'Starts on', value: startsOn });
    sections.push({ title: 'Shape', order: 3, panel: 'General', fields: shape });
  }

  // ----- Style
  if (hasTreads(s)) {
    sections.push({
      title: 'Tread',
      order: 10,
      panel: 'Style',
      fields: [
        { kind: 'length', label: 'Tread Overhang', value: s.nosing, min: 0, max: 3, set: (v) => commit((x) => (x.nosing = v)) },
        { kind: 'length', label: 'Tread Thickness', value: L.treadThickness, min: 0.5, max: 4, set: (v) => commit((x) => (x.treadThickness = v)) },
      ],
    });
    const open: Field[] = [{ kind: 'checkbox', label: 'Open Risers', value: !!s.openRisers, set: (on) => commit((x) => (on ? (x.openRisers = true) : delete x.openRisers)) }];
    if (s.type !== 'spiral') {
      open.push({ kind: 'checkbox', label: 'Open Underneath', value: s.openUnderneath !== false, set: (on) => commit((x) => (on ? delete x.openUnderneath : (x.openUnderneath = false))) });
      if (s.openUnderneath === false) open.push({ kind: 'length', label: 'Side Inset', value: s.skirtInset ?? 0, min: -6, max: 12, set: (v) => commit((x) => (x.skirtInset = v)) });
    }
    sections.push({ title: 'Open Options', order: 10.5, panel: 'Style', fields: open });
    if (!s.openRisers && s.type !== 'spiral') {
      sections.push({
        title: 'Runner',
        order: 11,
        panel: 'Style',
        fields: [
          { kind: 'length', label: 'Runner Width', value: s.runnerWidth ?? 0, min: 0, max: s.width, set: (v) => commit((x) => (v > 0 ? (x.runnerWidth = v) : delete x.runnerWidth)) },
          { kind: 'checkbox', label: 'Runner Tucked', value: s.runnerTucked !== false, set: (on) => commit((x) => (on ? delete x.runnerTucked : (x.runnerTucked = false))) },
        ],
      });
    }
    if (s.type !== 'spiral') {
      sections.push({
        title: 'Use Walkline',
        order: 12,
        panel: 'Style',
        fields: [
          { kind: 'length', label: s.type === 'curved' ? 'Walkline from Inner Edge' : 'Walkline from Edge', value: s.walkline ?? WALKLINE, min: 1, max: s.width, set: (v) => commit((x) => (x.walkline = v)) },
          { kind: 'checkbox', label: 'Show Walkline', value: !!s.showWalkline, set: (on) => commit((x) => (on ? (x.showWalkline = true) : delete x.showWalkline)) },
        ],
      });
      sections.push({
        title: 'Top Landing',
        order: 13,
        panel: 'Style',
        fields: [
          { kind: 'checkbox', label: 'Nosing at Top Landing', value: s.nosingAtTop !== false, set: (on) => commit((x) => (on ? delete x.nosingAtTop : (x.nosingAtTop = false))) },
          { kind: 'checkbox', label: 'Riser Surface at Top Landing', value: s.riserAtTop !== false, set: (on) => commit((x) => (on ? delete x.riserAtTop : (x.riserAtTop = false))) },
        ],
      });
    }
  }

  if (s.type !== 'landing') {
    sections.push({
      title: 'Options',
      order: 14,
      panel: 'Style',
      fields: [
        {
          kind: 'checkbox',
          label: 'Automatic Railing Openings',
          value: s.railOpenings !== false,
          set: (on) => commit((x) => (on ? delete x.railOpenings : (x.railOpenings = false))),
        },
      ],
    });
  }

  // ----- Stringers
  if (hasTreads(s) && s.type !== 'spiral') {
    const style = s.stringers ?? 'closed';
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Stringer Style',
        value: style,
        options: [
          { value: 'closed', label: '2 Closed Side Stringers' },
          { value: 'open', label: 'Open (cut) Side Stringers' },
          { value: 'center', label: '1 Center Stringer' },
        ],
        set: (v) => commit((x) => (x.stringers = v as StringerStyle)),
      },
    ];
    if (style === 'closed') fields.push({ kind: 'length', label: 'Height Above Tread', value: s.stringerAbove ?? STRINGER_ABOVE, min: 0, max: 12, set: (v) => commit((x) => (x.stringerAbove = v)) });
    fields.push({ kind: 'length', label: 'Height Below Tread', value: s.stringerBelow ?? STRINGER_BELOW, min: 1, max: 24, set: (v) => commit((x) => (x.stringerBelow = v)) });
    sections.push({ title: 'Stringer Style', order: 15, panel: 'Stringers', fields });
  }

  // ----- Plan Display
  if (s.type !== 'landing') {
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Display on Floor Above',
        value: s.displayAbove === false ? 'never' : s.displayAbove === 'always' ? 'always' : 'auto',
        options: [
          { value: 'auto', label: 'Automatic' },
          { value: 'always', label: 'Always' },
          { value: 'never', label: 'Never' },
        ],
        set: (v) => commit((x) => (v === 'never' ? (x.displayAbove = false) : v === 'always' ? (x.displayAbove = 'always') : delete x.displayAbove)),
      },
      { kind: 'checkbox', label: 'Has Breakline', value: s.breakline !== false, set: (on) => commit((x) => (on ? delete x.breakline : (x.breakline = false))) },
    ];
    if (s.breakline !== false && s.type !== 'ramp' && s.type !== 'spiral') {
      const looks = [
        { value: 'normal', label: 'Normal' },
        { value: 'outline', label: 'Outline' },
        { value: 'nothing', label: 'Nothing' },
      ];
      fields.push(
        {
          kind: 'length',
          label: 'Distance from Start',
          value: s.breakAt ?? breakDistance(L) ?? pathLength(L),
          min: 0,
          max: pathLength(L),
          set: (v) => commit((x) => (x.breakAt = v)),
        },
        {
          kind: 'select',
          label: 'Current Floor Display (after break)',
          value: s.breakAfter ?? 'outline',
          options: looks,
          set: (v) => commit((x) => (v === 'outline' ? delete x.breakAfter : (x.breakAfter = v as BreakDisplay))),
        },
        {
          kind: 'select',
          label: 'Floor Above Display (before break)',
          value: s.breakBefore ?? 'nothing',
          options: looks,
          set: (v) => commit((x) => (v === 'nothing' ? delete x.breakBefore : (x.breakBefore = v as BreakDisplay))),
        },
      );
    }
    if (s.type !== 'ramp') {
      fields.push({
        kind: 'checkbox',
        label: 'Open the floor above automatically',
        value: s.autoStairwell !== false,
        set: (on) => commit((x) => (on ? delete x.autoStairwell : (x.autoStairwell = false))),
      });
      const problem = autoStairwellProblem(d0, s);
      if (!problem) fields.push({ kind: 'button', label: 'Auto Stairwell (Stairwell room with railings)', run: () => runAutoStairwell(app, id) });
    }
    sections.push({ title: 'Plan Display', order: 30, panel: 'Plan Display', fields });
  } else {
    sections.push({
      title: 'Stairwell',
      order: 30,
      panel: 'Plan Display',
      fields: [{ kind: 'checkbox', label: 'Open the floor above if headroom is short', value: s.autoStairwell !== false, set: (on) => commit((x) => (on ? delete x.autoStairwell : (x.autoStairwell = false))) }],
    });
  }

  // ----- Railing
  sections.push(...railingSections(app, s, info, commit));

  // ----- Newels/Balusters and Rails
  const style = s.railStyle ?? def.railStyle;
  const nb: Field[] = [
    { kind: 'checkbox', label: 'Has Newel Posts', value: s.newels !== false, set: (on) => commit((x) => (on ? delete x.newels : (x.newels = false))) },
    { kind: 'length', label: 'Newel Width', value: s.newelWidth ?? (s.type === 'spiral' ? 2 : NEWEL_WIDTH), min: 1, max: 12, set: (v) => commit((x) => (x.newelWidth = v)) },
  ];
  if (style === 'balusters') {
    nb.push({ kind: 'length', label: 'Baluster Width', value: s.balusterWidth ?? BALUSTER_WIDTH, min: 0.5, max: 6, set: (v) => commit((x) => (x.balusterWidth = v)) });
    if (hasTreads(s) && s.type !== 'landing')
      nb.push({ kind: 'number', label: 'Balusters per Tread', value: s.balustersPerTread ?? 2, min: 1, max: 4, step: 1, set: (v) => commit((x) => (x.balustersPerTread = Math.round(v))) });
  }
  sections.push({ title: 'Newels and Balusters', order: 22, panel: 'Newels/Balusters', fields: nb });
  if (style !== 'solid') {
    sections.push({
      title: 'Handrail',
      order: 23,
      panel: 'Rails',
      fields: [
        { kind: 'length', label: 'Handrail Width', value: s.handrailWidth ?? HANDRAIL_WIDTH, min: 1, max: 8, set: (v) => commit((x) => (x.handrailWidth = v)) },
        { kind: 'length', label: 'Handrail Height', value: s.handrailHeight ?? HANDRAIL_HEIGHT, min: 0.75, max: 8, set: (v) => commit((x) => (x.handrailHeight = v)) },
      ],
    });
  }

  // ----- Materials
  sections.push({ title: 'Materials', order: 35, panel: 'Materials', fields: materialFields(app, s, stairSlots(s)) });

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

function railingSections(app: App, s: Stair, info: StairInfo, commit: (fn: (x: Stair, d: PlanData) => void) => void): PropSection[] {
  const def = stairDefaults(app.store.data);
  const rails: Field[] = [];
  const sectionsF: Field[] = [];
  const styleSel: Field = {
    kind: 'select',
    label: 'Style',
    value: s.railStyle ?? def.railStyle,
    options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
    set: (v) => commit((x) => (x.railStyle = v as RailStyle)),
  };
  if (s.type === 'landing') {
    rails.push(
      { kind: 'checkbox', label: 'Railings on open edges', value: !!s.railLeft, set: (on) => commit((x) => (x.railLeft = on)) },
      { kind: 'length', label: 'Rail Height', value: s.landingRailHeight ?? s.railHeight ?? def.railHeight, min: 24, max: 60, set: (v) => commit((x) => (x.landingRailHeight = v)) },
      { kind: 'length', label: 'Horizontal Offset', value: s.railOffset ?? 0, min: -6, max: 12, set: (v) => commit((x) => (x.railOffset = v)) },
      styleSel,
    );
    // Selected Edge: Automatic / No Railing / Has Railing, per edge.
    const open = new Set(openLandingEdges(app.store.data, info).map((e) => e.edge));
    LANDING_EDGE_LABELS.forEach((label, i) => {
      const key = `edge:${i}`;
      const mode = s.railEdges?.[key] ?? 'auto';
      const auto = mode === 'auto' ? (landingRailed(s) && open.has(i) ? ' (railed)' : ' (none)') : '';
      sectionsF.push({ kind: 'select', label: `${label}${auto}`, value: mode, options: RAIL_MODES, set: (v) => commit((x) => setEdgeMode(x, key, v)) });
    });
    return [
      { title: 'Railing', order: 20, panel: 'Railing', fields: rails },
      { title: 'Railing per Edge', order: 21, panel: 'Railing', fields: sectionsF },
    ];
  }
  const H = s.railHeight ?? def.railHeight;
  rails.push({ kind: 'length', label: s.type === 'ramp' ? 'Rail Height' : 'Stair Rail Height', value: H, min: 24, max: 60, set: (v) => commit((x) => (x.railHeight = v)) });
  if (s.type === 'l' || s.type === 'u')
    rails.push({ kind: 'length', label: 'Landing Rail Height', value: s.landingRailHeight ?? H, min: 24, max: 60, set: (v) => commit((x) => (x.landingRailHeight = v)) });
  rails.push({ kind: 'length', label: 'Horizontal Offset', value: s.railOffset ?? 0, min: -6, max: 12, set: (v) => commit((x) => (x.railOffset = v)) });
  if (s.type === 'spiral') {
    rails.push({
      kind: 'checkbox',
      label: 'Outer Railing',
      value: s.railLeft !== false || s.railRight !== false,
      set: (on) =>
        commit((x) => {
          x.railLeft = on;
          x.railRight = on;
        }),
    });
  } else {
    rails.push(
      { kind: 'checkbox', label: 'Railing On Left', value: s.railLeft !== false, set: (on) => commit((x) => (x.railLeft = on)) },
      { kind: 'checkbox', label: 'Railing On Right', value: s.railRight !== false, set: (on) => commit((x) => (x.railRight = on)) },
    );
    if (s.type !== 'ramp') {
      rails.push(
        { kind: 'checkbox', label: 'Railing at Wall Left', value: !!s.wallRailLeft, set: (on) => commit((x) => (on ? (x.wallRailLeft = true) : delete x.wallRailLeft)) },
        { kind: 'checkbox', label: 'Railing at Wall Right', value: !!s.wallRailRight, set: (on) => commit((x) => (on ? (x.wallRailRight = true) : delete x.wallRailRight)) },
      );
    }
  }
  rails.push(styleSel);
  // Per section: Automatic (railed unless against a wall) / Has Railing / No Railing.
  const eff = stairRails(app.store.data, info);
  for (const sec of eff.sections) {
    if (s.type === 'spiral' && !L0(info, sec.side)) continue;
    const tag = sec.mode === 'auto' ? (sec.atWall ? ' (at wall)' : '') : '';
    sectionsF.push({ kind: 'select', label: `${sec.label}${tag}`, value: sec.mode, options: RAIL_MODES, set: (v) => commit((x) => setEdgeMode(x, sec.id, v)) });
  }
  const out: PropSection[] = [{ title: 'Railing', order: 20, panel: 'Railing', fields: rails }];
  if (sectionsF.length) out.push({ title: 'Railing per Section', order: 21, panel: 'Railing', fields: sectionsF });
  return out;
}

const L0 = (info: StairInfo, side: 'left' | 'right'): boolean => info.L[side].segs.length > 0;

/** Plan point at the middle of a stair's top edge. */
function topMid(d: PlanData, s: Stair): Vec2 {
  const info = stairInfo(d, s);
  return toPlan(info.f, scale(add(info.L.top[0], info.L.top[1]), 0.5));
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
