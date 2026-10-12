// CAD Blocks (Chief X18 [M p.357–363]): two or more CAD objects and text
// grouped so they behave as one object. Make CAD Block (Edit Toolbar, with
// CAD and text selected) stores the objects as a block definition and puts
// an instance in their place, its insertion point at their centre; Explode
// CAD Block turns an instance back into its parts. Instances move, rotate,
// reflect, copy and resize (CAD Block Specification: name, position,
// angle, width and height); unused definitions are purged. CAD > CAD Block
// Management lists the definitions (rename, delete, insert).

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { add, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData, type PlanSettings } from '../../core/model';
import { registerCommand, registerDrawer, registerEntityType, registerNormalizer, registerProps, registerTool, type Field, type PropSection } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { SELECT_COLOR } from '../../core/render2d';
import { drawTextNote, textBoxOf } from '../annotations/draw';
import type { TextNote } from '../annotations/types';
import { annoSnap, drawSnapMarker, type AnnoSnap } from '../annotations/snapping';
import { cadDefaultsOf, findShape, r3 } from './data';
import { drawShape, PICK_CAD } from './draw';
import { cadLayerField } from './entity';
import { reflectPoint, shapeOutline } from './geom';
import type { CadShape } from './types';

/** A block definition: its parts, relative to the insertion point (0, 0). */
export interface CadBlockDef {
  id: string;
  name: string;
  shapes: CadShape[];
  texts?: TextNote[];
}

/** A placed block: a definition at an insertion point, turned and scaled. */
export interface CadBlock {
  id: string;
  levelId: string;
  def: string;
  at: Vec2;
  /** Radians, clockwise on screen. */
  angle?: number;
  /** Scale across (sx) and along (sy) the block; negative sy = reflected. */
  sx?: number;
  sy?: number;
  layer?: string;
}

declare module '../../core/model' {
  interface PlanData {
    cadBlockDefs?: CadBlockDef[];
    cadBlocks?: CadBlock[];
  }
}

/** Rotate a vector by angle (radians, clockwise on screen). */
const rot = (v: Vec2, a: number): Vec2 => ({ x: v.x * Math.cos(a) - v.y * Math.sin(a), y: v.x * Math.sin(a) + v.y * Math.cos(a) });

export const findBlock = (d: PlanData, id: string): CadBlock | undefined => d.cadBlocks?.find((b) => b.id === id);
export const findDef = (d: PlanData, id: string): CadBlockDef | undefined => d.cadBlockDefs?.find((b) => b.id === id);

// ---------------------------------------------------------------------------
// Placing a definition's parts

/** A local point of a block in the plan. */
export function blockPoint(b: CadBlock, p: Vec2): Vec2 {
  const q = rot({ x: p.x * (b.sx ?? 1), y: p.y * (b.sy ?? 1) }, b.angle ?? 0);
  return r3(add(b.at, q));
}

/** A plan point in a block's local frame. */
export function blockLocal(b: CadBlock, p: Vec2): Vec2 {
  const q = rot(sub(p, b.at), -(b.angle ?? 0));
  return { x: q.x / (b.sx || 1), y: q.y / (b.sy || 1) };
}

/** A definition shape as it stands in the plan for an instance. */
export function placeShape(s: CadShape, b: CadBlock, levelId = b.levelId): CadShape {
  const sx = b.sx ?? 1;
  const sy = b.sy ?? 1;
  const k = Math.sqrt(Math.abs(sx * sy));
  const out: CadShape = { ...s, levelId, pts: s.pts.map((p) => blockPoint(b, p)) };
  if (s.kind === 'circle') {
    if (Math.abs(Math.abs(sx) - Math.abs(sy)) > 1e-6) {
      out.kind = 'ellipse';
      out.rx = (s.r ?? 0) * Math.abs(sx);
      out.ry = (s.r ?? 0) * Math.abs(sy);
      out.rot = b.angle ?? 0;
      delete out.r;
    } else out.r = (s.r ?? 0) * k;
  } else if (s.kind === 'ellipse') {
    out.rx = (s.rx ?? 0) * Math.abs(sx);
    out.ry = (s.ry ?? 0) * Math.abs(sy);
    out.rot = (sx * sy < 0 ? -(s.rot ?? 0) : s.rot ?? 0) + (b.angle ?? 0);
  }
  return out;
}

/** A definition text as it stands in the plan for an instance. */
export function placeText(t: TextNote, b: CadBlock, levelId = b.levelId): TextNote {
  const k = Math.sqrt(Math.abs((b.sx ?? 1) * (b.sy ?? 1)));
  const out: TextNote = { ...t, levelId, at: blockPoint(b, t.at), size: Math.round(t.size * k * 1000) / 1000 };
  const angle = (t.angle ?? 0) + (b.angle ?? 0);
  if (Math.abs(angle) > 1e-9) out.angle = angle;
  else delete out.angle;
  if (t.width) out.width = Math.round(t.width * k * 1000) / 1000;
  if (t.leaders) out.leaders = t.leaders.map((l) => ({ ...l, pts: l.pts.map((p) => blockPoint(b, p)) }));
  return out;
}

/** Bounds of a definition's parts in its own frame. */
export function defBounds(def: CadBlockDef, settings: PlanSettings = {} as PlanSettings): { minX: number; minY: number; maxX: number; maxY: number } {
  const pts: Vec2[] = [];
  for (const s of def.shapes) pts.push(...shapeOutline(s));
  for (const t of def.texts ?? []) {
    const b = textBoxOf(settings, t);
    pts.push(...[{ x: b.x0, y: b.y0 }, { x: b.x1, y: b.y0 }, { x: b.x1, y: b.y1 }, { x: b.x0, y: b.y1 }].map(b.toPlan));
  }
  if (!pts.length) return { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  return {
    minX: Math.min(...pts.map((p) => p.x)),
    minY: Math.min(...pts.map((p) => p.y)),
    maxX: Math.max(...pts.map((p) => p.x)),
    maxY: Math.max(...pts.map((p) => p.y)),
  };
}

/** A name not used by another definition ("Block 3"). */
export function uniqueBlockName(d: PlanData, base = 'Block'): string {
  const names = new Set((d.cadBlockDefs ?? []).map((x) => x.name));
  let n = 1;
  while (names.has(`${base} ${n}`)) n++;
  return `${base} ${n}`;
}

/**
 * Make a block of the given CAD shapes and texts inside a commit: they are
 * removed and replaced by one instance, its insertion point at their centre.
 */
export function makeBlock(d: PlanData, shapeIds: string[], textIds: string[], levelId: string): string | null {
  const shapes = (d.cadShapes ?? []).filter((s) => shapeIds.includes(s.id));
  const texts = (d.annotations ?? []).filter((a): a is TextNote => a.kind === 'text' && textIds.includes(a.id));
  if (shapes.length + texts.length < 2) return null;
  const pts = [
    ...shapes.flatMap((s) => shapeOutline(s)),
    ...texts.flatMap((t) => {
      const b = textBoxOf(d.settings, t);
      return [{ x: b.x0, y: b.y0 }, { x: b.x1, y: b.y1 }].map(b.toPlan);
    }),
  ];
  const minX = Math.min(...pts.map((p) => p.x));
  const maxX = Math.max(...pts.map((p) => p.x));
  const minY = Math.min(...pts.map((p) => p.y));
  const maxY = Math.max(...pts.map((p) => p.y));
  const c = r3({ x: (minX + maxX) / 2, y: (minY + maxY) / 2 });
  const local = (p: Vec2): Vec2 => r3(sub(p, c));
  const def: CadBlockDef = {
    id: newId('cbd'),
    name: uniqueBlockName(d),
    shapes: shapes.map((s) => ({ ...s, id: newId('cad'), levelId: '', pts: s.pts.map(local) })),
  };
  if (texts.length) def.texts = texts.map((t) => ({ ...t, id: newId('an'), levelId: '', at: local(t.at), leaders: t.leaders?.map((l) => ({ ...l, pts: l.pts.map(local) })) }));
  const inst: CadBlock = { id: newId('cb'), levelId, def: def.id, at: c };
  (d.cadBlockDefs ??= []).push(def);
  (d.cadBlocks ??= []).push(inst);
  d.cadShapes = (d.cadShapes ?? []).filter((s) => !shapeIds.includes(s.id));
  d.annotations = (d.annotations ?? []).filter((a) => !(a.kind === 'text' && textIds.includes(a.id)));
  return inst.id;
}

/** Explode a block instance inside a commit: its parts come back as CAD objects and text. Returns their refs. */
export function explodeBlock(d: PlanData, id: string): EntityRef[] {
  const b = findBlock(d, id);
  const def = b && findDef(d, b.def);
  if (!b || !def) return [];
  const out: EntityRef[] = [];
  for (const s of def.shapes) {
    const x = { ...placeShape(s, b), id: newId('cad') };
    if (b.layer && !s.layer) x.layer = b.layer;
    (d.cadShapes ??= []).push(x);
    out.push({ type: 'cad', id: x.id });
  }
  for (const t of def.texts ?? []) {
    const x = { ...placeText(t, b), id: newId('an') };
    (d.annotations ??= []).push(x);
    out.push({ type: 'text', id: x.id });
  }
  d.cadBlocks = (d.cadBlocks ?? []).filter((x) => x.id !== id);
  return out;
}

// ---------------------------------------------------------------------------
// Data upkeep: instances need a definition and a floor; unused definitions are purged.

registerNormalizer((d) => {
  if (!d.cadBlocks?.length && !d.cadBlockDefs?.length) return;
  const levels = new Set(d.levels.map((l) => l.id));
  const defs = new Set((d.cadBlockDefs ?? []).map((x) => x.id));
  if (d.cadBlocks) d.cadBlocks = d.cadBlocks.filter((b) => levels.has(b.levelId) && defs.has(b.def));
  const used = new Set((d.cadBlocks ?? []).map((b) => b.def));
  if (d.cadBlockDefs) d.cadBlockDefs = d.cadBlockDefs.filter((x) => used.has(x.id));
});

// ---------------------------------------------------------------------------
// Drawing and the entity

const blockLayer = (b: CadBlock): string => b.layer ?? 'cad';

function drawBlock(app: App, d: import('../../core/drawing').DrawingBuilder, b: CadBlock, color?: string): void {
  const def = findDef(app.store.data, b.def);
  if (!def) return;
  const size = cadDefaultsOf(app.store.data.settings).arrowSize;
  for (const s of def.shapes) drawShape(d, placeShape(s, b), color, size);
  for (const t of def.texts ?? []) drawTextNote(d, placeText(t, b), app.store.data.settings, color);
}

registerDrawer({
  id: 'cad-blocks',
  order: 76,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const b of app.store.data.cadBlocks ?? []) {
      if (b.levelId !== level.id) continue;
      d.with({ layer: blockLayer(b), ref: { type: 'cad-block', id: b.id }, pick: PICK_CAD }, () => drawBlock(app, d, b));
    }
  },
});

registerEntityType({
  id: 'cad-block',
  title: () => 'CAD Block',
  exists: (app, id) => !!findBlock(app.store.data, id),
  levelOf: (app, id) => findBlock(app.store.data, id)?.levelId,
  layerOf: (app, id) => {
    const b = findBlock(app.store.data, id);
    return b ? blockLayer(b) : 'cad';
  },
  remove(d, id) {
    if (d.cadBlocks) d.cadBlocks = d.cadBlocks.filter((b) => b.id !== id);
  },
  translate(d, id, delta) {
    const b = findBlock(d, id);
    if (b) b.at = r3(add(b.at, delta));
  },
  rotate(d, id, angle, about) {
    const b = findBlock(d, id);
    if (!b) return;
    b.at = r3(add(about, rot(sub(b.at, about), angle)));
    const a = Math.round(((b.angle ?? 0) + angle) * 1e6) / 1e6;
    if (Math.abs(a) > 1e-9) b.angle = a;
    else delete b.angle;
  },
  reflect(d, id, p, q) {
    const b = findBlock(d, id);
    if (!b) return;
    // Mirror = flip the block's local y, then turn it so its x axis is mirrored too.
    const m = Math.atan2(q.y - p.y, q.x - p.x);
    b.at = reflectPoint(b.at, p, q);
    b.angle = Math.round((2 * m - (b.angle ?? 0)) * 1e6) / 1e6;
    b.sy = -(b.sy ?? 1);
  },
  copy: (app, id) => {
    const b = findBlock(app.store.data, id);
    const def = b && findDef(app.store.data, b.def);
    return b && def ? { block: { ...b }, def: JSON.parse(JSON.stringify(def)) as CadBlockDef } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { block?: CadBlock; def?: CadBlockDef } | null;
    if (!src?.block || !src.def) return null;
    // The same definition when it is still here (Chief copies share it); else bring it along.
    let def = findDef(d, src.block.def);
    if (!def) {
      def = { ...src.def, id: src.block.def };
      (d.cadBlockDefs ??= []).push(def);
    }
    const b: CadBlock = { ...src.block, id: newId('cb'), levelId, def: def.id, at: r3(add(src.block.at, delta)) };
    (d.cadBlocks ??= []).push(b);
    return b.id;
  },
  bounds(app, id) {
    const b = findBlock(app.store.data, id);
    const def = b && findDef(app.store.data, b.def);
    if (!b || !def) return null;
    const bb = defBounds(def, app.store.data.settings);
    const pts = [
      { x: bb.minX, y: bb.minY },
      { x: bb.maxX, y: bb.minY },
      { x: bb.maxX, y: bb.maxY },
      { x: bb.minX, y: bb.maxY },
    ].map((p) => blockPoint(b, p));
    return { minX: Math.min(...pts.map((p) => p.x)), minY: Math.min(...pts.map((p) => p.y)), maxX: Math.max(...pts.map((p) => p.x)), maxY: Math.max(...pts.map((p) => p.y)) };
  },
  overlay(app, id, d) {
    // The block's box and its insertion point (Chief's Move handle sits there).
    const b = findBlock(app.store.data, id);
    const def = b && findDef(app.store.data, b.def);
    if (!b || !def) return;
    const bb = defBounds(def, app.store.data.settings);
    const box = [
      { x: bb.minX, y: bb.minY },
      { x: bb.maxX, y: bb.minY },
      { x: bb.maxX, y: bb.maxY },
      { x: bb.minX, y: bb.maxY },
    ].map((p) => blockPoint(b, p));
    d.polygon(box, { stroke: { color: SELECT_COLOR, width: 0.75, dash: [4, 3] } });
    const k = 4 / Math.max(app.editor.zoom, 0.05);
    d.line({ x: b.at.x - k, y: b.at.y }, { x: b.at.x + k, y: b.at.y }, { color: SELECT_COLOR, width: 1 });
    d.line({ x: b.at.x, y: b.at.y - k }, { x: b.at.x, y: b.at.y + k }, { color: SELECT_COLOR, width: 1 });
  },
  open(app) {
    app.ui.showPanel('properties');
  },
});

// ---------------------------------------------------------------------------
// CAD Block Specification

function editBlock(app: App, id: string, fn: (b: CadBlock, d: PlanData) => void): void {
  app.store.commit((d) => {
    const b = findBlock(d, id);
    if (b) fn(b, d);
  });
}

registerProps({
  id: 'cad-block',
  type: 'cad-block',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const b = findBlock(app.store.data, ref.id);
    const def = b && findDef(app.store.data, b.def);
    if (!b || !def) return null;
    const bb = defBounds(def, app.store.data.settings);
    const w0 = Math.max(bb.maxX - bb.minX, 0.01);
    const h0 = Math.max(bb.maxY - bb.minY, 0.01);
    const sx = b.sx ?? 1;
    const sy = b.sy ?? 1;
    const deg = Math.round(((-(b.angle ?? 0) * 180) / Math.PI) * 100) / 100;
    const general: Field[] = [
      {
        kind: 'text',
        label: 'Name',
        value: def.name,
        set: (v) =>
          app.store.commit((d) => {
            const x = findDef(d, def.id);
            if (x && v.trim()) x.name = v.trim();
          }),
      },
      { kind: 'info', label: 'Parts', value: `${def.shapes.length} CAD, ${def.texts?.length ?? 0} text` },
      { kind: 'length', label: 'X Position', value: b.at.x, set: (v) => editBlock(app, b.id, (x) => (x.at = { x: v, y: x.at.y })) },
      { kind: 'length', label: 'Y Position', value: b.at.y, set: (v) => editBlock(app, b.id, (x) => (x.at = { x: x.at.x, y: v })) },
      { kind: 'angle', label: 'Angle', value: ((deg % 360) + 360) % 360, set: (v) => editBlock(app, b.id, (x) => (v ? (x.angle = Math.round(((-v * Math.PI) / 180) * 1e6) / 1e6) : delete x.angle)) },
    ];
    const size: Field[] = [
      { kind: 'length', label: 'Width', value: w0 * Math.abs(sx), min: 0.1, set: (v) => editBlock(app, b.id, (x) => (x.sx = Math.sign(x.sx ?? 1) * (v / w0))) },
      { kind: 'length', label: 'Height', value: h0 * Math.abs(sy), min: 0.1, set: (v) => editBlock(app, b.id, (x) => (x.sy = Math.sign(x.sy ?? 1) * (v / h0))) },
      { kind: 'number', label: 'Width Factor', value: Math.round(Math.abs(sx) * 1000) / 1000, min: 0.01, max: 1000, step: 0.1, set: (v) => editBlock(app, b.id, (x) => (x.sx = Math.sign(x.sx ?? 1) * v)) },
      { kind: 'number', label: 'Height Factor', value: Math.round(Math.abs(sy) * 1000) / 1000, min: 0.01, max: 1000, step: 0.1, set: (v) => editBlock(app, b.id, (x) => (x.sy = Math.sign(x.sy ?? 1) * v)) },
      {
        kind: 'button',
        label: 'Original Size',
        run: () =>
          editBlock(app, b.id, (x) => {
            x.sx = Math.sign(x.sx ?? 1);
            x.sy = Math.sign(x.sy ?? 1);
            if (x.sx === 1) delete x.sx;
            if (x.sy === 1) delete x.sy;
          }),
      },
    ];
    return [
      { title: 'CAD Block', panel: 'General', order: 0, fields: general },
      { title: 'Size', panel: 'General', order: 1, fields: size },
      { title: 'Layer', panel: 'Layer', order: 9, fields: [cadLayerField(blockLayer(b), (v) => editBlock(app, b.id, (x) => (v === 'cad' ? delete x.layer : (x.layer = v))))] },
    ];
  },
});

// ---------------------------------------------------------------------------
// Edit Toolbar: Make CAD Block / Explode CAD Block

const eligible = (app: App, r: EntityRef): boolean => (r.type === 'cad' && !!findShape(app.store.data, r.id)) || (r.type === 'text' && !!app.store.data.annotations?.some((a) => a.id === r.id && a.kind === 'text'));

registerEditTool({
  id: 'cad.makeBlock',
  label: 'Make CAD Block',
  order: 264,
  types: ['cad', 'text'],
  views: ['plan'],
  description: 'Group the selected CAD objects and text into a CAD block that moves, rotates and resizes as one object.',
  appliesTo: (app, refs) => refs.length >= 2 && refs.every((r) => eligible(app, r)),
  run(app, refs) {
    let id: string | null = null;
    app.store.commit((d) => {
      id = makeBlock(
        d,
        refs.filter((r) => r.type === 'cad').map((r) => r.id),
        refs.filter((r) => r.type === 'text').map((r) => r.id),
        app.levelId,
      );
    });
    if (id) app.editor.setSelection([{ type: 'cad-block', id }]);
  },
});

registerEditTool({
  id: 'cad.explodeBlock',
  label: 'Explode CAD Block',
  order: 265,
  types: ['cad-block'],
  views: ['plan'],
  description: 'Separate the selected CAD blocks into their CAD objects and text.',
  appliesTo: (_app, refs) => refs.every((r) => r.type === 'cad-block'),
  run(app, refs) {
    // Chief: a block resized out of its proportions cannot be exploded.
    const stretched = refs.some((r) => {
      const b = findBlock(app.store.data, r.id);
      return !!b && Math.abs(Math.abs(b.sx ?? 1) - Math.abs(b.sy ?? 1)) > 1e-6;
    });
    if (stretched) {
      app.ui.toast('A CAD block resized out of proportion cannot be exploded: click Original Size in its specification first.', 'info');
      return;
    }
    const out: EntityRef[] = [];
    app.store.commit((d) => {
      for (const r of refs) out.push(...explodeBlock(d, r.id));
    });
    if (out.length) app.editor.setSelection(out);
  },
});

// ---------------------------------------------------------------------------
// Insert a block (CAD Block Management > Insert): click where its insertion point goes.

const insert = { def: null as string | null, hover: null as AnnoSnap | null };

registerTool({
  id: 'edit-insert-cad-block',
  label: 'Insert CAD Block',
  cursor: 'crosshair',
  description: 'Click where the CAD block\'s insertion point goes.',
  hint: () => 'Click where the CAD block goes (its insertion point). Esc ends.',
  deactivate: () => {
    insert.hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0 || !insert.def) return;
    const def = insert.def;
    if (!findDef(app.store.data, def)) return;
    const at = annoSnap(app, e.p).point;
    const id = newId('cb');
    app.store.commit((d) => (d.cadBlocks ??= []).push({ id, levelId: app.levelId, def, at: r3(at) }));
    app.setTool('select');
    app.editor.setSelection([{ type: 'cad-block', id }]);
  },
  pointerMove(app, e) {
    insert.hover = annoSnap(app, e.p);
  },
  keyDown(app, e) {
    if (e.key !== 'Escape') return false;
    app.setTool('select');
    return true;
  },
  overlay(app, d) {
    const h = insert.hover;
    if (h && insert.def) drawBlock(app, d, { id: 'preview', levelId: app.levelId, def: insert.def, at: h.point }, SELECT_COLOR);
    drawSnapMarker(app, d, h);
  },
});

// ---------------------------------------------------------------------------
// CAD > CAD Block Management

registerCommand({
  id: 'cad.blockManagement',
  label: 'CAD Block Management…',
  menu: 'Annotate/CAD',
  order: 230,
  description: 'List the CAD block definitions in this plan: rename them, delete unused ones, or insert one.',
  async run(app) {
    const defs = app.store.data.cadBlockDefs ?? [];
    if (!defs.length) {
      app.ui.toast('There are no CAD blocks in this plan. Select two or more CAD objects and click Make CAD Block on the Edit Toolbar.', 'info');
      return;
    }
    const used = (id: string): number => (app.store.data.cadBlocks ?? []).filter((b) => b.def === id).length;
    const st = { def: defs[0].id, name: defs[0].name };
    const res = await app.ui.dialog({
      title: 'CAD Block Management',
      width: '460px',
      sections: [
        {
          title: 'CAD Blocks',
          fields: [
            {
              kind: 'select',
              label: 'CAD Block',
              value: st.def,
              options: defs.map((x) => ({ value: x.id, label: `${x.name} (${used(x.id)} placed)` })),
              set: (v) => {
                st.def = v;
                st.name = defs.find((x) => x.id === v)?.name ?? st.name;
              },
            },
            { kind: 'text', label: 'Rename To', value: st.name, set: (v) => (st.name = v.trim()) },
          ],
        },
      ],
      buttons: [
        { id: 'insert', label: 'Insert', primary: true },
        { id: 'rename', label: 'Rename' },
        { id: 'cancel', label: 'Close' },
      ],
    });
    if (res === 'rename' && st.name) {
      app.store.commit((d) => {
        const x = findDef(d, st.def);
        if (x) x.name = st.name;
      });
    } else if (res === 'insert') {
      insert.def = st.def;
      app.setTool('edit-insert-cad-block');
    }
  },
});

