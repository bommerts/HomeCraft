// Room labels stay readable over light fixtures. A ceiling fan or a light
// centred in a room (Auto Place Lights puts single fixtures at the room's
// centre, where the room label is) would otherwise draw its symbol through
// the room name, size and area. Like a CAD text mask, each room-label line
// that crosses an electrical symbol gets a paper-coloured background box
// (`bg`), so the text sits on a clean patch with the symbol still visible
// around it. White maps to the plan background on dark plans, and the mask
// prints and exports with the label.
//
// This drawer runs right after the room labels (order 85) and only touches
// their text primitives' background.

import { primBounds, type Prim, type TextPrim } from '../../core/drawing';
import { catalog, registerDrawer } from '../../core/registry';
import { elecMeta } from './items';

const LABEL_LAYERS = new Set(['room-labels', 'room-dims']);

type Box = { minX: number; minY: number; maxX: number; maxY: number };

/** Approximate box of a centred single-line text primitive (plan inches). */
export function textBox(t: Pick<TextPrim, 'at' | 'text' | 'size' | 'bold'>): Box {
  const lines = t.text.split('\n');
  const chars = Math.max(...lines.map((l) => l.length));
  const halfW = (chars * t.size * (t.bold ? 0.6 : 0.55)) / 2 + t.size * 0.3;
  const halfH = (t.size * 1.2 * lines.length) / 2 + t.size * 0.1;
  return { minX: t.at.x - halfW, maxX: t.at.x + halfW, minY: t.at.y - halfH, maxY: t.at.y + halfH };
}

export function overlaps(a: Box, b: Box): boolean {
  return a.minX < b.maxX && a.maxX > b.minX && a.minY < b.maxY && a.maxY > b.minY;
}

/** Ids of the light fixtures and electrical devices drawn in a display list. */
function isFixture(id: string, objectCatalog: Map<string, string>): boolean {
  const cid = objectCatalog.get(id);
  if (!cid) return false;
  return !!elecMeta(cid) || !!catalog.get(cid)?.lights;
}

registerDrawer({
  id: 'electrical-label-mask',
  order: 85.5,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const labels = d.prims.filter((p): p is TextPrim => p.k === 'text' && LABEL_LAYERS.has(p.layer) && !p.ref && !p.bg && !p.px);
    if (!labels.length) return;
    const objectCatalog = new Map(app.store.objectsOn(level.id).map((o) => [o.id, o.catalogId]));
    // The symbol bounds of each fixture on this level, from the prims already drawn.
    const byObject = new Map<string, Prim[]>();
    for (const p of d.prims) {
      if (p.ref?.type !== 'object' || !isFixture(p.ref.id, objectCatalog)) continue;
      let list = byObject.get(p.ref.id);
      if (!list) byObject.set(p.ref.id, (list = []));
      list.push(p);
    }
    if (!byObject.size) return;
    const boxes: Box[] = [];
    for (const prims of byObject.values()) {
      const b = primBounds(prims);
      if (b) boxes.push(b);
    }
    for (const t of labels) {
      const tb = textBox(t);
      if (boxes.some((b) => overlaps(tb, b))) t.bg = '#ffffff';
    }
  },
});
