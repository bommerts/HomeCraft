// Placement tools: Empty Opening (O) plus quick tools for sliding doors,
// garage doors, bay and bow windows. Clicking a wall places the opening at
// the nearest free spot; doors swing toward the side of the wall you click
// (as in Chief Architect). Menu commands under Openings > Doors / Windows /
// Doorways & Niches start placing any library style.

import type { App } from '../../core/app';
import { DrawingBuilder } from '../../core/drawing';
import { closestOnSegment, dot, perp, sub, type Vec2 } from '../../core/geometry';
import { clampOpening, newId, pointOnWall, wallDir, wallLength, type Opening, type Wall } from '../../core/model';
import { openingStyles, registerCommand, registerTool, type Field, type OpeningFrame, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { freeOffset, hostsOpenings, startPlacingOpening } from '../openings/index';
import { drawOpening2d } from './plan2d';
import { sizeCode } from './shapes';
import { specs } from './styles';

interface ToolState {
  style: string;
  width: number | null;
  height: number | null;
  sill: number | null;
  hover: { wallId: string; offset: number; ok: boolean; side: number } | null;
}

function nearestWall(app: App, p: Vec2, maxD: number): { wall: Wall; point: Vec2; d: number } | null {
  let best: { wall: Wall; point: Vec2; d: number } | null = null;
  for (const w of app.store.wallsOn(app.levelId)) {
    if (!hostsOpenings(w)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d < maxD + w.thickness / 2 && (!best || c.d < best.d)) best = { wall: w, point: c.point, d: c.d };
  }
  return best;
}

function fits(w: Wall, width: number): boolean {
  return wallLength(w) >= width + w.thickness + 2;
}

function sizeOf(st: ToolState): { width: number; height: number; sill: number } {
  const spec = specs.get(st.style);
  const def = openingStyles.get(st.style)?.defaults ?? spec?.defaults ?? { width: 36, height: 80, sill: 0 };
  const kind = openingStyles.get(st.style)?.kind ?? spec?.kind ?? 'opening';
  return { width: st.width ?? def.width, height: st.height ?? def.height, sill: kind === 'door' ? 0 : st.sill ?? def.sill };
}

/** The opening the tool would place for the cursor at p (or null). */
function candidate(app: App, st: ToolState, p: Vec2): { o: Opening; wall: Wall; ok: boolean } | null {
  const size = sizeOf(st);
  const hit = nearestWall(app, p, 24 / Math.max(app.editor.zoom, 0.05) + 6);
  if (!hit) return null;
  const w = hit.wall;
  const want = Math.round(dot(sub(hit.point, w.a), wallDir(w)));
  const free = fits(w, size.width) ? freeOffset(w, app.store.data.openings, size.width, want) : null;
  const kind = openingStyles.get(st.style)?.kind ?? specs.get(st.style)?.kind ?? 'opening';
  const side = dot(sub(p, hit.point), perp(wallDir(w)));
  const o: Opening = { id: 'preview', wallId: w.id, kind, style: st.style, offset: free ?? want, width: size.width, height: size.height, sill: size.sill };
  if (kind === 'door' && side < 0) o.swingRight = true;
  o.height = Math.max(6, Math.min(o.height, w.height - o.sill - 2));
  return { o, wall: w, ok: free !== null };
}

function frameFor(app: App, o: Opening, w: Wall): OpeningFrame {
  const u = wallDir(w);
  const s0 = o.offset - o.width / 2;
  const s1 = o.offset + o.width / 2;
  return { wall: w, u, n: perp(u), s0, s1, c0: pointOnWall(w, s0), c1: pointOnWall(w, s1), floorY: app.store.elevation(w.levelId) };
}

interface PlaceToolOptions {
  id: string;
  label: string;
  group: 'doors' | 'windows';
  key?: string;
  order: number;
  icon: string;
  /** Styles offered in the tool's settings (first is the default). */
  styles: string[];
  noun: string;
}

const states = new Map<string, ToolState>();

/** Pick the style a placement tool uses (e.g. from a menu command). */
export function setToolStyle(toolId: string, styleId: string): void {
  const st = states.get(toolId);
  if (st) Object.assign(st, { style: styleId, width: null, height: null, sill: null });
}

function placeTool(opts: PlaceToolOptions): void {
  const st: ToolState = { style: opts.styles[0], width: null, height: null, sill: null, hover: null };
  states.set(opts.id, st);
  registerTool({
    id: opts.id,
    label: opts.label,
    group: opts.group,
    menu: 'Openings',
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    hint: () => {
      const s = openingStyles.get(st.style);
      return `Click on a wall to place ${s ? `a ${s.label.toLowerCase()}` : `an ${opts.noun}`}${s?.kind === 'door' ? ' — it swings toward the side you click' : ''}. Esc ends.`;
    },
    deactivate() {
      st.hover = null;
    },
    pointerMove(app, e) {
      const c = candidate(app, st, e.p);
      st.hover = c ? { wallId: c.wall.id, offset: c.o.offset, ok: c.ok, side: c.o.swingRight ? -1 : 1 } : null;
      app.editor.requestDraw();
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const c = candidate(app, st, e.p);
      if (!c) return;
      const size = sizeOf(st);
      if (!fits(c.wall, size.width)) {
        app.ui.toast(`That wall is too short for a ${formatLength(size.width)} ${opts.noun}.`);
        return;
      }
      if (!c.ok) {
        app.ui.toast(`There isn't room for a ${formatLength(size.width)} ${opts.noun} there without overlapping another door or window.`);
        return;
      }
      const o: Opening = { ...c.o, id: newId('o') };
      const w = c.wall;
      app.store.commit((d) => {
        clampOpening(w, o);
        d.openings.push(o);
      });
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        app.setTool('select');
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const hv = st.hover;
      if (!hv) return;
      const w = app.store.wall(hv.wallId);
      if (!w) return;
      const size = sizeOf(st);
      const o: Opening = { id: 'preview', wallId: w.id, kind: openingStyles.get(st.style)?.kind ?? 'opening', style: st.style, offset: hv.offset, width: size.width, height: size.height, sill: size.sill };
      if (hv.side < 0 && o.kind === 'door') o.swingRight = true;
      const f = frameFor(app, o, w);
      const h = w.thickness / 2 + 1;
      const ok = hv.ok;
      const q = (c: Vec2, s: number): Vec2 => ({ x: c.x + f.n.x * s, y: c.y + f.n.y * s });
      d.polygon([q(f.c0, h), q(f.c1, h), q(f.c1, -h), q(f.c0, -h)], {
        fill: ok ? 'rgba(47,125,225,0.22)' : 'rgba(194,65,45,0.25)',
        stroke: { color: ok ? '#2f7de1' : '#c2412d', width: 1 },
      });
      if (!ok) return;
      const sub2 = new DrawingBuilder('overlay');
      try {
        drawOpening2d(app, sub2, o, f);
      } catch {
        return;
      }
      for (const p of sub2.prims) {
        p.layer = 'overlay';
        if (p.k === 'poly' && p.stroke) p.stroke = { ...p.stroke, color: '#2f7de1' };
        if (p.k === 'arc' && p.stroke) p.stroke = { ...p.stroke, color: '#2f7de1' };
        if (p.k === 'poly' && p.fill && p.fill !== 'transparent') p.fill = 'rgba(255,255,255,0.85)';
        d.add(p);
      }
    },
    idleProps(app) {
      const size = sizeOf(st);
      const kind = openingStyles.get(st.style)?.kind;
      const fields: Field[] = [];
      if (opts.styles.length > 1) {
        fields.push({
          kind: 'select',
          label: 'Style',
          value: st.style,
          options: opts.styles.filter((id) => openingStyles.get(id)).map((id) => ({ value: id, label: openingStyles.get(id)!.label })),
          set: (v) => {
            Object.assign(st, { style: v, width: null, height: null, sill: null });
            app.ui.refreshPanels();
          },
        });
      }
      fields.push(
        { kind: 'length', label: 'Width', value: size.width, min: 6, set: (v) => (st.width = v) },
        { kind: 'length', label: 'Height', value: size.height, min: 6, set: (v) => (st.height = v) },
      );
      if (kind !== 'door') fields.push({ kind: 'length', label: 'Sill height', value: size.sill, min: 0, set: (v) => (st.sill = v) });
      fields.push({ kind: 'info', label: 'Size code', value: sizeCode(size.width, size.height) });
      fields.push({
        kind: 'button',
        label: 'Use style defaults',
        run: () => {
          Object.assign(st, { width: null, height: null, sill: null });
          app.ui.refreshPanels();
        },
      });
      fields.push({ kind: 'button', label: 'Browse all doors & windows…', run: () => app.ui.showPanel('openings-library') });
      const sections: PropSection[] = [{ title: `New ${opts.noun}s`, fields }];
      return sections;
    },
  });
}

const ICON = {
  opening: '<svg viewBox="0 0 16 16"><path d="M1.5 6h3v4h-3zM11.5 6h3v4h-3z" fill="currentColor"/><path d="M4.5 4.5c1-2 6-2 7 0" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4.5 8h7" stroke="currentColor" stroke-width="1" stroke-dasharray="1.5 1.5"/></svg>',
  sliding: '<svg viewBox="0 0 16 16"><path d="M1 7h2M13 7h2" stroke="currentColor" stroke-width="2"/><rect x="3" y="5" width="6" height="2" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="7" y="8" width="6" height="2" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M8 13h5m-1.5-1.3L13 13l-1.5 1.3" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  garage: '<svg viewBox="0 0 16 16"><path d="M1 13V6l7-4 7 4v7" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4 13V8h8v5M4 9.7h8M4 11.4h8" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  bay: '<svg viewBox="0 0 16 16"><path d="M1 6h3l2.5 3.5h3L12 6h3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M4 4.5h8" stroke="currentColor" stroke-width="1"/></svg>',
  bow: '<svg viewBox="0 0 16 16"><path d="M1 6h2.5" stroke="currentColor" stroke-width="1.5"/><path d="M3.5 6q4.5 6 9 0" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M12.5 6H15" stroke="currentColor" stroke-width="1.5"/></svg>',
};

placeTool({
  id: 'opening',
  label: 'Empty Opening',
  group: 'doors',
  key: 'o',
  order: 5,
  icon: ICON.opening,
  styles: ['cased-opening', 'opening-arched', 'opening-wrapped', 'opening-pass-through', 'window-niche'],
  noun: 'opening',
});
placeTool({ id: 'sliding-door', label: 'Sliding Door', group: 'doors', order: 10, icon: ICON.sliding, styles: ['door-sliding-2', 'door-sliding-3', 'door-bypass', 'door-pocket', 'door-barn'], noun: 'sliding door' });
placeTool({ id: 'garage-door', label: 'Garage Door', group: 'doors', order: 20, icon: ICON.garage, styles: ['door-garage-16', 'door-garage-9'], noun: 'garage door' });
placeTool({ id: 'bay-window', label: 'Bay Window', group: 'windows', order: 10, icon: ICON.bay, styles: ['window-bay', 'window-box', 'window-garden'], noun: 'bay window' });
placeTool({ id: 'bow-window', label: 'Bow Window', group: 'windows', order: 11, icon: ICON.bow, styles: ['window-bow'], noun: 'bow window' });

// ---------------------------------------------------------------------------
// Menu commands: Openings > Doors / Windows / Doorways & Niches

/** Quick tools that own a style: their menu entries use the quick tool. */
const QUICK: Record<string, string> = {
  'door-sliding-2': 'sliding-door',
  'door-sliding-3': 'sliding-door',
  'door-garage-16': 'garage-door',
  'door-garage-9': 'garage-door',
  'window-bay': 'bay-window',
  'window-box': 'bay-window',
  'window-garden': 'bay-window',
  'window-bow': 'bow-window',
  'cased-opening': 'opening',
  'opening-arched': 'opening',
  'opening-wrapped': 'opening',
  'opening-pass-through': 'opening',
  'window-niche': 'opening',
};

/** Start placing a style: with its quick tool when it has one, else the core Door/Window tool. */
export function placeStyle(app: App, styleId: string): void {
  const tool = QUICK[styleId];
  if (tool && states.has(tool)) {
    setToolStyle(tool, styleId);
    app.select(null);
    if (app.tool === tool) app.editor.setTool(tool);
    else app.setTool(tool);
    app.ui.refreshPanels();
    return;
  }
  startPlacingOpening(app, styleId);
}

const MENU: [string, string[]][] = [
  ['Openings/Doors', ['hinged', 'door-slab', 'door-shaker', 'door-double', 'door-entry', 'door-sliding-2', 'door-bypass', 'door-pocket', 'door-bifold-2', 'door-barn', 'door-garage-16', 'door-fixed', 'door-shower']],
  ['Openings/Windows', ['double-hung', 'window-single-hung', 'window-fixed', 'window-casement', 'window-awning', 'window-hopper', 'window-sliding-2', 'window-bay', 'window-box', 'window-bow', 'window-garden', 'window-round-top', 'window-transom', 'window-octagon', 'window-round']],
  ['Openings/Doorways & Niches', ['cased-opening', 'opening-arched', 'opening-wrapped', 'opening-pass-through', 'window-niche']],
];

MENU.forEach(([menu, ids], mi) => {
  ids.forEach((id, i) => {
    const s = specs.get(id);
    if (!s) return;
    registerCommand({
      id: `dwl.place.${id}`,
      label: s.family === 'garage' ? 'Garage Door' : s.label,
      menu,
      order: 100 + mi * 100 + i,
      run: (app) => placeStyle(app, id),
    });
  });
});

registerCommand({
  id: 'dwl.library',
  label: 'Doors & Windows Library…',
  menu: 'Openings',
  order: 40,
  separator: true,
  run: (app) => app.ui.showPanel('openings-library'),
});
