// Beams: the 'beam' entity (move, rotate, stretch by its ends, copy/paste),
// the Beam tool (click two points), properties, the plan symbol (a dashed
// double line with a "3-2x10 BEAM" label) and the 3D box hanging from the
// ceiling.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, norm, perp, scale, sub, v, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerMaterial,
  registerProps,
  registerSnapPoints,
  registerTool,
  registerToolGroup,
  type Field,
  type Handle,
  type PropSection,
  type ToolPointer,
} from '../../core/registry';
import { formatLength, parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { ceilingHeightAt } from '../ceilings/resolve';
import { BEAM_DEFAULTS, LUMBER, PLY, beamLabel, beamLength, isBuiltUp, nominalFor, type Beam, type BeamMaterial } from './beam-data';
import { beamGeometry } from './beam-mesh';

registerLayer({ id: 'beams', name: 'Beams & Columns', group: 'Architectural', order: 33, has3d: true });
registerToolGroup({ id: 'structure', label: 'Structure', order: 45 });

/** Exposed beams are framing lumber (the Materials feature supplies the textured SPF in its init). */
export const BEAM_WOOD = 'lumber-spf';
registerMaterial({ id: BEAM_WOOD, name: 'Lumber (SPF)', category: 'Wood & Lumber', color: '#dcbf8f', roughness: 0.82 });

const INK = '#34322d';
const PREVIEW = '#2f7de1';
const EDGE: Stroke = { color: INK, width: 1, dash: [9, 4] };

const beamsOf = (d: PlanData): Beam[] => d.beams ?? [];
const findBeam = (d: PlanData, id: string): Beam | undefined => beamsOf(d).find((b) => b.id === id);
export const beam = (app: App, id: string): Beam | undefined => findBeam(app.store.data, id);

/** Plan outline of a beam. */
export function beamOutline(b: Pick<Beam, 'a' | 'b' | 'width'>): Vec2[] {
  const n = scale(perp(norm(sub(b.b, b.a))), b.width / 2);
  return [add(b.a, n), add(b.b, n), sub(b.b, n), sub(b.a, n)];
}

/** Height of a beam's top above its floor: its own setting, else the ceiling at its middle. */
export function beamTop(app: App, b: Beam): number {
  if (b.top !== undefined) return b.top;
  return ceilingHeightAt(app, b.levelId, scale(add(b.a, b.b), 0.5));
}

const rot = (p: Vec2, about: Vec2, angle: number): Vec2 => {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

// ---------------------------------------------------------------------------
// Entity

registerEntityType({
  id: 'beam',
  title: (app, id) => {
    const b = beam(app, id);
    return b ? `Beam (${beamLabel(b).replace(/ BEAM$/, '')})` : 'Beam';
  },
  exists: (app, id) => !!beam(app, id),
  levelOf: (app, id) => beam(app, id)?.levelId,
  remove(d, id) {
    if (d.beams) d.beams = d.beams.filter((b) => b.id !== id);
  },
  translate(d, id, delta) {
    const b = findBeam(d, id);
    if (!b) return;
    b.a = add(b.a, delta);
    b.b = add(b.b, delta);
  },
  rotate(d, id, angle, about) {
    const b = findBeam(d, id);
    if (!b) return;
    b.a = rot(b.a, about, angle);
    b.b = rot(b.b, about, angle);
  },
  copy: (app, id) => {
    const b = beam(app, id);
    return b ? { beam: clone(b), finish: app.store.data.materials[`${id}:body`] } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { beam?: Beam; finish?: string };
    if (!src?.beam?.a) return null;
    const b: Beam = { ...clone(src.beam), id: newId('bm'), levelId, a: add(src.beam.a, delta), b: add(src.beam.b, delta) };
    (d.beams ??= []).push(b);
    if (src.finish) d.materials[`${b.id}:body`] = src.finish;
    return b.id;
  },
  handles(app, id): Handle[] {
    const b = beam(app, id);
    if (!b) return [];
    return (['a', 'b'] as const).map((end) => ({
      p: { ...b[end] },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => {
        const other = { ...b[end === 'a' ? 'b' : 'a'] };
        return {
          move(_p: Vec2, e: ToolPointer) {
            const target = e.snap({ from: other, free: e.shift }).point;
            const x = findBeam(a.store.data, id);
            if (x && dist(target, other) >= 1) x[end] = { ...target };
          },
        };
      },
    }));
  },
  overlay(app, id, d) {
    const b = beam(app, id);
    if (b) lengthDimension(app, d, b.a, b.b, b.width);
  },
});

registerSnapPoints({
  id: 'beams',
  points: (app, levelId) => beamsOf(app.store.data).filter((b) => b.levelId === levelId).flatMap((b) => [b.a, b.b]),
});

// ---------------------------------------------------------------------------
// Properties

const MATERIALS = [
  { value: 'wood', label: 'Wood (exposed)' },
  { value: 'drywall', label: 'Drywall wrapped' },
];

function sizeOptions(): { value: string; label: string }[] {
  return [...LUMBER.filter((l) => l.depth >= 5).map((l) => ({ value: String(l.depth), label: `${l.nominal} (${formatLength(l.depth)})` })), { value: 'custom', label: 'Custom' }];
}

/** Fields shared by a beam's properties and the Beam tool's settings. */
function sizeFields(get: () => Pick<Beam, 'plies' | 'width' | 'depth' | 'material' | 'top'>, set: (fn: (b: Beam | NewBeam) => void) => void, ceilingNow: number): Field[] {
  const b = get();
  const fields: Field[] = [
    {
      kind: 'number',
      label: 'Plies',
      value: b.plies,
      min: 1,
      max: 8,
      step: 1,
      set: (n) =>
        set((x) => {
          const plies = Math.max(1, Math.min(8, Math.round(n)));
          // A built-up beam's width follows its ply count.
          if (Math.abs(x.width - x.plies * PLY) < 0.06) x.width = plies * PLY;
          x.plies = plies;
        }),
    },
    {
      kind: 'select',
      label: 'Lumber',
      value: isBuiltUp(b) ? String(b.depth) : 'custom',
      options: sizeOptions(),
      set: (val) =>
        set((x) => {
          if (val !== 'custom') {
            // Dimensional lumber: whole plies of 1 1/2" boards.
            if (!isBuiltUp(x)) {
              x.plies = Math.max(1, Math.min(8, Math.round(x.width / PLY)));
              x.width = x.plies * PLY;
            }
            x.depth = Number(val);
            return;
          }
          // Custom: a solid beam (LVL, glulam) of the same overall size, its width and depth set freely.
          x.plies = 1;
          if (nominalFor(x.depth) && Math.abs(x.width - PLY) < 0.06) x.width = 3.5;
        }),
    },
    { kind: 'length', label: 'Width', value: b.width, min: 0.5, max: 48, set: (w) => set((x) => (x.width = w)) },
    { kind: 'length', label: 'Depth', value: b.depth, min: 0.5, max: 48, set: (dd) => set((x) => (x.depth = dd)) },
    {
      kind: 'checkbox',
      label: 'Top at ceiling',
      value: b.top === undefined,
      set: (on) => set((x) => (on ? delete x.top : (x.top = Math.round(ceilingNow * 100) / 100))),
    },
  ];
  if (b.top !== undefined) fields.push({ kind: 'length', label: 'Top height', value: b.top, min: 1, max: 1200, set: (h) => set((x) => (x.top = h)) });
  fields.push({ kind: 'select', label: 'Material', value: b.material, options: MATERIALS, set: (m) => set((x) => (x.material = m as BeamMaterial)) });
  return fields;
}

registerProps({
  id: 'beam',
  type: 'beam',
  order: 0,
  sections(app, ref): PropSection | null {
    const b = beam(app, ref.id);
    if (!b) return null;
    const edit = (fn: (x: Beam, d: PlanData) => void): void =>
      app.store.commit((d) => {
        const x = findBeam(d, ref.id);
        if (x) fn(x, d);
      });
    const top = beamTop(app, b);
    const fields: Field[] = [
      {
        kind: 'length',
        label: 'Length',
        value: beamLength(b),
        min: 1,
        set: (L) => edit((x) => (x.b = add(x.a, scale(norm(sub(x.b, x.a)), L)))),
      },
      ...sizeFields(() => b, (fn) => edit((x) => fn(x)), top),
      { kind: 'info', label: 'Bottom height', value: formatLength(top - b.depth) },
      {
        kind: 'material',
        label: 'Finish',
        value: app.store.data.materials[`${b.id}:body`] ?? null,
        set: (m) =>
          app.store.commit((d) => {
            if (m) d.materials[`${b.id}:body`] = m;
            else delete d.materials[`${b.id}:body`];
          }),
      },
      { kind: 'text', label: 'Label', value: b.label ?? '', set: (t) => edit((x) => (t.trim() ? (x.label = t.trim()) : delete x.label)) },
      { kind: 'info', label: 'Plan label', value: beamLabel(b) },
      { kind: 'button', label: 'Delete beam', danger: true, run: () => app.editor.deleteSelection() },
    ];
    return { title: 'Beam', order: 0, fields };
  },
});

// ---------------------------------------------------------------------------
// Plan

/** Text angle that reads left-to-right (or bottom-to-top) along direction u. */
function readable(u: Vec2): number {
  let a = Math.atan2(u.y, u.x);
  if (a > Math.PI / 2 + 1e-6) a -= Math.PI;
  if (a <= -Math.PI / 2 + 1e-6) a += Math.PI;
  return a;
}

/** The beam symbol: a dashed outline (it is above the plan's cut) with its label alongside. */
export function drawBeam(d: DrawingBuilder, b: Pick<Beam, 'a' | 'b' | 'width'>, label: string, stroke: Stroke = EDGE, fill = 'rgba(120, 96, 64, 0.06)'): void {
  if (beamLength(b) < 0.5) return;
  d.polygon(beamOutline(b), { stroke, fill });
  const u = norm(sub(b.b, b.a));
  const angle = readable(u);
  const up = { x: Math.sin(angle), y: -Math.cos(angle) };
  const mid = scale(add(b.a, b.b), 0.5);
  d.text(add(mid, scale(up, b.width / 2 + 1.5)), label, { size: 6, color: stroke.color, angle, baseline: 'bottom', bold: true });
}

registerDrawer({
  id: 'beams',
  order: 45,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const b of beamsOf(app.store.data)) {
      if (b.levelId !== level.id) continue;
      d.with({ layer: 'beams', ref: { type: 'beam', id: b.id }, pick: 2 }, () => drawBeam(d, b, beamLabel(b)));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

registerBuilder3D({
  id: 'beams',
  order: 45,
  build(ctx) {
    beamsOf(ctx.plan).forEach((b, i) => {
      if (!ctx.store.level(b.levelId) || beamLength(b) < 1) return;
      const elev = ctx.elevation(b.levelId);
      const top = elev + beamTop(ctx.app, b);
      // A hair's difference keeps the undersides of crossing beams from flickering.
      const bottom = top - b.depth - (i % 4) * 0.02;
      const meta = { layer: 'beams', ref: { type: 'beam', id: b.id }, levelId: b.levelId, surface: `${b.id}:body` };
      if (b.material === 'drywall') {
        ctx.prism(beamOutline(b), bottom, top, ctx.mat(`${b.id}:body`, 'paint-ceiling'), meta);
      } else {
        // Exposed lumber: one board per ply, the grain running along the beam.
        const builtUp = isBuiltUp(b);
        const geo = beamGeometry({ a: b.a, b: b.b, width: b.width, plies: builtUp ? b.plies : 1 }, bottom, top);
        ctx.add(new THREE.Mesh(geo, ctx.mat(`${b.id}:body`, BEAM_WOOD)), { ...meta, keepUVs: true });
      }
      ctx.addBlocker({ a: b.a, b: b.b, thickness: b.width, y0: bottom, y1: top });
    });
  },
});

// ---------------------------------------------------------------------------
// Beam tool

type NewBeam = Pick<Beam, 'plies' | 'width' | 'depth' | 'material' | 'top'>;
const newBeam: NewBeam = { ...BEAM_DEFAULTS };

const tool = {
  start: null as Vec2 | null,
  cursor: null as Vec2 | null,
  typed: '',
  /** The mouse is still down on the start point (Chief: click and drag a beam). */
  dragging: false,
};

function resetTool(app: App): void {
  tool.start = null;
  tool.typed = '';
  tool.dragging = false;
  app.editor.setLengthEntry(null);
}

function placeBeam(app: App, a: Vec2, b: Vec2): void {
  if (dist(a, b) < 6) return;
  const nb: Beam = { id: newId('bm'), levelId: app.levelId, a: { ...a }, b: { ...b }, ...clone(newBeam) };
  if (nb.top === undefined) delete nb.top;
  app.store.commit((d) => (d.beams ??= []).push(nb));
}

registerTool({
  id: 'beam',
  label: 'Beam',
  group: 'structure',
  menu: 'Build/Structure',
  order: 50,
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="5.5" width="13" height="5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-dasharray="2.6 1.4"/></svg>',
  hint: () =>
    tool.start
      ? 'Click the beam’s other end, or type a length and press Enter. Shift: 45°/90° only; Ctrl: any angle. Esc cancels.'
      : 'Floor/Ceiling Beam: drag from one end to the other, or click both ends. Beams hang from the ceiling; open one to set its size.',
  deactivate: (app) => resetTool(app),
  pointerDown(app, e) {
    if (e.button === 2) {
      resetTool(app);
      return;
    }
    const p = e.snap({ from: tool.start, free: e.shift }).point;
    if (!tool.start) {
      tool.start = p;
      tool.dragging = true;
      return;
    }
    placeBeam(app, tool.start, p);
    resetTool(app);
  },
  pointerMove(_app, e) {
    tool.cursor = e.snap({ from: tool.start, free: e.shift }).point;
  },
  pointerUp(app, e) {
    // Click and drag draws the beam on release; a click without dragging waits for a second click.
    if (!tool.dragging || !tool.start) return;
    tool.dragging = false;
    const p = e.snap({ from: tool.start, free: e.shift }).point;
    if (dist(tool.start, p) < 12) return;
    placeBeam(app, tool.start, p);
    resetTool(app);
  },
  keyDown(app, e) {
    if (e.key === 'Escape') {
      if (!tool.start) return false;
      resetTool(app);
      return true;
    }
    if (!tool.start || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && !tool.typed) && !(/[mcMC]/.test(e.key) && !tool.typed)) {
      tool.typed += e.key;
      app.editor.setLengthEntry(`Length: ${tool.typed}`);
      return true;
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      tool.typed = tool.typed.slice(0, -1);
      app.editor.setLengthEntry(tool.typed ? `Length: ${tool.typed}` : null);
      return true;
    }
    if (e.key === 'Enter') {
      const L = parseLength(tool.typed);
      const start = tool.start;
      if (L && L > 0) {
        let dir = norm(sub(tool.cursor ?? app.editor.mouse, start));
        if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
        placeBeam(app, start, add(start, scale(dir, L)));
      }
      resetTool(app);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = tool.start;
    const b = tool.cursor;
    if (!a || !b || dist(a, b) < 0.5) return;
    const preview = { a, b, width: newBeam.width };
    drawBeam(d, preview, beamLabel({ id: '', levelId: '', ...preview, ...newBeam }), { color: PREVIEW, width: 1, dash: [9, 4] }, 'rgba(47,125,225,0.12)');
    lengthDimension(app, d, a, b, newBeam.width);
  },
  idleProps(app) {
    const ceiling = ceilingHeightAt(app, app.levelId, app.editor.mouse);
    const set = (fn: (b: Beam | NewBeam) => void): void => {
      fn(newBeam as Beam);
      app.ui.refreshPanels();
    };
    return [
      {
        title: 'New beams',
        fields: [
          ...sizeFields(() => newBeam, set, ceiling),
          { kind: 'info', label: 'Label', value: beamLabel({ id: '', levelId: '', a: v(0, 0), b: v(1, 0), ...newBeam }) },
        ],
      },
    ];
  },
});
