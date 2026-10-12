// Stair tools (toolbar group "Stairs", menu Build > Stairs):
//   Straight Stair (S) — drag from the bottom toward the top; a click places
//                        a full-height stair facing the preview's direction.
//   L-Shaped, Winder, U-Shaped, Spiral and Curved stairs — click to place
//                        (drag to aim the first flight).
//   Ramp               — drag its length (1:12); a click places a 30" ramp.
//   Landing            — click for a 39" square; drag a rectangle.
// Stairs snap their sides to nearby wall faces; a side against a wall gets
// no railing. R rotates the preview by 90°.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { cross, dist, dot, norm, sub, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerTool, type Field, type PropSection, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { drawStairSymbol } from './draw2d';
import { riserSummary, rotationOf } from './entity';
import { resolveHeights, stairInfo, startPoint, treadForRun } from './heights';
import { footprint, layoutBounds, toLocal, toPlan, type SidePath } from './layout';
import { RAIL_STYLE_LABELS, TYPE_LABELS, clampStair, isTurning, makeStair, stairDefaults, type RailStyle, type Stair, type StairType } from './model';

// ---------------------------------------------------------------------------
// Settings for new stairs (shared by the stair tools; start from plan defaults)

interface NewStairSettings {
  width: Partial<Record<StairType, number>>;
  tread: number | null;
  rails: 'both' | 'left' | 'right' | 'none';
  railStyle: RailStyle | null;
  turn: 'left' | 'right';
}

const settings: NewStairSettings = { width: {}, tread: null, rails: 'both', railStyle: null, turn: 'right' };

/** A new stair for the tools: plan defaults plus the tool settings. */
function newStair(app: App, type: StairType, at: Vec2, rotation: number): Stair {
  const s = makeStair(app.store.data, type, 'preview', app.levelId, Math.round(at.x * 1000) / 1000, Math.round(at.y * 1000) / 1000, rotation);
  const w = settings.width[type];
  if (w) s.width = w;
  if (settings.tread && type !== 'ramp' && type !== 'landing' && type !== 'spiral') s.tread = settings.tread;
  if (settings.railStyle) s.railStyle = settings.railStyle;
  if (isTurning(s)) s.turn = settings.turn;
  if (type !== 'landing' && type !== 'spiral') {
    s.railLeft = settings.rails === 'both' || settings.rails === 'left';
    s.railRight = settings.rails === 'both' || settings.rails === 'right';
  }
  clampStair(s);
  return s;
}

// ---------------------------------------------------------------------------
// Snapping stair outlines to wall faces

/**
 * Shift a stair so edges of its footprint that run close and parallel to a
 * wall face sit against it (along the stair's local x only, or x and y).
 * Sides that end up against a wall lose their railing.
 */
export function snapToWalls(app: App, s: Stair, axes: 'x' | 'xy'): Stair {
  const d = app.store.data;
  const info = stairInfo(d, s);
  const { L, f } = info;
  const tol = Math.min(18, Math.max(2, 14 / Math.max(app.editor.zoom, 0.01)));
  const b = layoutBounds(L);
  const centre = toPlan(f, { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
  type Hit = { off: number; a: Vec2; b: Vec2 };
  const best: { x: Hit | null; y: Hit | null } = { x: null, y: null };
  const walls = app.store.wallsOn(s.levelId).filter((w) => w.thickness >= 2.5);
  // The ends where people step on and off never snap against a wall.
  const onEnd = (a: Vec2, b: Vec2): boolean =>
    [L.bottom, L.top].some(([p, q]) => {
      const u = norm(sub(q, p));
      return Math.abs(cross(u, sub(a, p))) < 0.5 && Math.abs(cross(u, sub(b, p))) < 0.5;
    });
  for (const poly of footprint(L)) {
    for (let i = 0; i < poly.length; i++) {
      const pl = poly[i];
      const ql = poly[(i + 1) % poly.length];
      if (s.type !== 'spiral' && onEnd(pl, ql)) continue;
      const p = toPlan(f, pl);
      const q = toPlan(f, ql);
      const len = dist(p, q);
      if (len < 6) continue;
      const u = norm(sub(q, p));
      for (const w of walls) {
        const wu = norm(sub(w.b, w.a));
        if (Math.abs(cross(wu, u)) > 0.01) continue;
        const wn = { x: -wu.y, y: wu.x };
        const se = dot(sub(p, w.a), wn);
        const sc = dot(sub(centre, w.a), wn);
        const target = (sc >= 0 ? 1 : -1) * (w.thickness / 2);
        const off = target - se;
        if (Math.abs(off) > tol) continue;
        // The edge and the wall must overlap along their length.
        const wl = dist(w.a, w.b);
        const t0 = dot(sub(p, w.a), wu);
        const t1 = dot(sub(q, w.a), wu);
        if (Math.min(Math.max(t0, t1), wl) - Math.max(Math.min(t0, t1), 0) < 6) continue;
        const along = { x: wn.x * off, y: wn.y * off };
        const lx = Math.abs(dot(wn, f.right));
        if (lx > 0.99) {
          const o = dot(along, f.right);
          if (!best.x || Math.abs(o) < Math.abs(best.x.off)) best.x = { off: o, a: pl, b: ql };
        } else if (axes === 'xy' && Math.abs(dot(wn, f.fwd)) > 0.99) {
          const o = dot(along, f.fwd);
          if (!best.y || Math.abs(o) < Math.abs(best.y.off)) best.y = { off: o, a: pl, b: ql };
        }
      }
    }
  }
  const out = { ...s };
  // A side of the stair that ends up against a wall needs no railing.
  const onSide = (path: SidePath, a: Vec2, b: Vec2): boolean => {
    const u = norm(sub(b, a));
    return path.segs.some((sg) => {
      if (Math.abs(cross(u, sub(sg.a, a))) > 0.5 || Math.abs(cross(u, sub(sg.b, a))) > 0.5) return false;
      const s0 = dot(sub(sg.a, a), u);
      const s1 = dot(sub(sg.b, a), u);
      return Math.min(Math.max(s0, s1), dist(a, b)) - Math.max(Math.min(s0, s1), 0) > 3;
    });
  };
  for (const [hit, axis] of [
    [best.x, f.right],
    [best.y, f.fwd],
  ] as const) {
    if (!hit) continue;
    out.x = Math.round((out.x + axis.x * hit.off) * 1000) / 1000;
    out.y = Math.round((out.y + axis.y * hit.off) * 1000) / 1000;
    if (s.type === 'spiral' || s.type === 'landing') continue;
    if (onSide(L.left, hit.a, hit.b)) out.railLeft = false;
    if (onSide(L.right, hit.a, hit.b)) out.railRight = false;
  }
  return out;
}

// ---------------------------------------------------------------------------
// Tool factory

type DragMode = 'run' | 'orient' | 'rect';

interface ToolOpts {
  id: string;
  type: StairType;
  label: string;
  order: number;
  key?: string;
  icon: string;
  drag: DragMode;
  hint: string;
}

function commitStair(app: App, s: Stair): void {
  const st: Stair = { ...s, id: newId('st'), levelId: app.levelId };
  app.store.commit((d) => {
    if (!Array.isArray(d.stairs)) d.stairs = [];
    d.stairs.push(st);
  });
}

function stairTool(o: ToolOpts): void {
  const st = {
    down: null as Vec2 | null,
    cur: null as Vec2 | null,
    rotation: 0,
    preview: null as Stair | null,
  };
  const reset = (): void => {
    st.down = null;
    st.preview = null;
  };
  /** The stair the tool would create now. */
  const build = (app: App, e: ToolPointer | null): Stair | null => {
    const cur = st.cur;
    if (!cur) return null;
    const down = st.down;
    const dragged = !!down && dist(down, cur) >= 12;
    if (o.drag === 'rect' && down && dragged) {
      const s = newStair(app, o.type, cur, st.rotation);
      const f = { o: down, right: { x: Math.cos(st.rotation), y: Math.sin(st.rotation) }, fwd: { x: Math.sin(st.rotation), y: -Math.cos(st.rotation) } };
      const q = toLocal(f, cur);
      s.width = Math.max(12, Math.round(Math.abs(q.x)));
      s.length = Math.max(12, Math.round(Math.abs(q.y)));
      const c = toPlan(f, { x: q.x / 2, y: q.y / 2 });
      s.x = Math.round(c.x * 1000) / 1000;
      s.y = Math.round(c.y * 1000) / 1000;
      return s;
    }
    if (o.drag === 'run' && down && dragged) {
      const rot = rotationOf(sub(cur, down));
      const s = newStair(app, o.type, down, rot);
      const run = Math.round(dist(down, cur));
      if (o.type === 'ramp') s.length = run;
      else s.tread = treadForRun(app.store.data, s, resolveHeights(app.store.data, s).rise, run);
      clampStair(s);
      return snapToWalls(app, s, 'x');
    }
    const rot = o.drag === 'orient' && down && dragged ? rotationOf(sub(cur, down)) : st.rotation;
    const at = o.drag === 'orient' && down ? down : cur;
    let s = newStair(app, o.type, at, rot);
    if (o.type === 'curved') {
      // The click is the bottom of the walkline; the stair's reference point is its arc centre.
      const sp = startPoint(s);
      s.x = Math.round((s.x + at.x - sp.x) * 1000) / 1000;
      s.y = Math.round((s.y + at.y - sp.y) * 1000) / 1000;
    }
    if (o.type !== 'landing') s = snapToWalls(app, s, o.type === 'straight' || o.type === 'ramp' ? 'x' : 'xy');
    void e;
    return s;
  };
  registerTool({
    id: o.id,
    label: o.label,
    group: 'stairs',
    menu: 'Build/Stairs',
    key: o.key,
    order: o.order,
    icon: o.icon,
    hint: () => (st.down ? 'Release to place. Esc cancels.' : `${o.hint} R rotates 90°. Shift: 45°/90° only; Ctrl: any angle.`),
    deactivate: () => {
      reset();
      st.cur = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        reset();
        return;
      }
      st.cur = e.snap().point;
      st.down = st.cur;
      st.preview = build(app, e);
    },
    pointerMove(app, e) {
      st.cur = st.down && o.drag !== 'rect' ? e.snap({ from: st.down, free: e.shift }).point : e.snap().point;
      st.preview = build(app, e);
    },
    pointerUp(app, e) {
      if (!st.down || e.button !== 0) return;
      st.cur = o.drag !== 'rect' ? e.snap({ from: st.down, free: e.shift }).point : e.snap().point;
      const s = build(app, e);
      reset();
      if (s) commitStair(app, s);
      st.preview = build(app, e);
    },
    keyDown(app, e) {
      if (e.key === 'Escape' && st.down) {
        reset();
        return true;
      }
      if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey && !e.altKey && !st.down) {
        st.rotation = (st.rotation + (e.shiftKey ? -Math.PI / 2 : Math.PI / 2) + Math.PI * 2) % (Math.PI * 2);
        st.preview = build(app, null);
        return true;
      }
      return false;
    },
    overlay(app, d: DrawingBuilder) {
      const s = st.preview;
      if (!s) return;
      try {
        const info = stairInfo(app.store.data, s);
        drawStairSymbol(d, app, info, 'preview');
        const px = 1 / Math.max(app.editor.zoom, 0.02);
        if (st.down && st.cur && dist(st.down, st.cur) >= 12 && o.drag === 'run') lengthDimension(app, d, st.down, st.cur, s.width + 8 * px);
        const b = layoutBounds(info.L);
        const at = toPlan(info.f, { x: (b.minX + b.maxX) / 2, y: b.minY - 30 * px });
        d.text(at, `${TYPE_LABELS[s.type]} · ${riserSummary(info)}`, { px: 11, bold: true, color: '#2f7de1', bg: 'rgba(255,255,255,0.92)' });
      } catch (err) {
        console.error(err);
      }
    },
    idleProps: (app) => toolProps(app, o.type),
  });
}

function toolProps(app: App, type: StairType): PropSection[] {
  const def = stairDefaults(app.store.data);
  const sample = makeStair(app.store.data, type, 'x', app.levelId, 0, 0);
  const fields: Field[] = [];
  const refresh = (): void => app.ui.refreshPanels();
  if (type === 'landing') {
    fields.push({
      kind: 'length',
      label: 'Size (single click)',
      value: settings.width.landing ?? sample.width,
      min: 12,
      set: (v) => {
        settings.width.landing = v;
      },
    });
  } else if (type !== 'spiral') {
    fields.push({
      kind: 'length',
      label: 'Width',
      value: settings.width[type] ?? sample.width,
      min: 12,
      set: (v) => {
        settings.width[type] = v;
      },
    });
  }
  if (type !== 'ramp' && type !== 'landing' && type !== 'spiral') {
    fields.push({
      kind: 'length',
      label: 'Tread depth',
      value: settings.tread ?? def.tread,
      min: 6,
      max: 20,
      set: (v) => {
        settings.tread = v;
      },
    });
  }
  if (isTurning({ type })) {
    fields.push({
      kind: 'select',
      label: 'Turns',
      value: settings.turn,
      options: [
        { value: 'right', label: 'Right (clockwise going up)' },
        { value: 'left', label: 'Left (counter-clockwise)' },
      ],
      set: (v) => {
        settings.turn = v === 'left' ? 'left' : 'right';
      },
    });
  }
  if (type !== 'landing' && type !== 'spiral') {
    fields.push({
      kind: 'select',
      label: 'Railings',
      value: settings.rails,
      options: [
        { value: 'both', label: 'Both sides' },
        { value: 'left', label: 'Left side' },
        { value: 'right', label: 'Right side' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => {
        settings.rails = v as NewStairSettings['rails'];
      },
    });
  }
  if (type !== 'landing') {
    fields.push({
      kind: 'select',
      label: 'Railing style',
      value: settings.railStyle ?? def.railStyle,
      options: Object.entries(RAIL_STYLE_LABELS).map(([value, label]) => ({ value, label })),
      set: (v) => {
        settings.railStyle = v as RailStyle;
      },
    });
  }
  fields.push({
    kind: 'button',
    label: 'Use plan defaults',
    run: () => {
      settings.width = {};
      settings.tread = null;
      settings.railStyle = null;
      settings.rails = 'both';
      refresh();
    },
  });
  const info = stairInfo(app.store.data, sample);
  fields.push({ kind: 'info', label: 'From this floor', value: type === 'landing' ? `Height ${formatLength(info.L.rise)}` : riserSummary(info) });
  return [{ title: `New ${TYPE_LABELS[type].toLowerCase()}s`, fields }];
}

// ---------------------------------------------------------------------------
// The tools

const I = (body: string): string => `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2">${body}</svg>`;

stairTool({
  id: 'stair',
  type: 'straight',
  label: 'Straight Stair',
  key: 's',
  order: 0,
  drag: 'run',
  hint: 'Drag from the bottom of the stair toward the top, or click to place a stair up to the next floor.',
  icon: I('<rect x="4" y="1.5" width="8" height="13"/><path d="M4 4.7h8M4 7.9h8M4 11.1h8" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-l',
  type: 'l',
  label: 'L-Shaped Stair',
  order: 1,
  drag: 'orient',
  hint: 'Click to place an L-shaped stair with a landing (drag to aim the first flight).',
  icon: I('<path d="M2 14.5V2h12v5.5H7.5v7z"/><path d="M2 11h5.5M2 8h5.5M10 2v5.5M12 2v5.5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-winder',
  type: 'winder',
  label: 'Winder Stair',
  order: 2,
  drag: 'orient',
  hint: 'Click to place an L-shaped stair with winder treads in the turn (drag to aim the first flight).',
  icon: I('<path d="M2 14.5V2h12v5.5H7.5v7z"/><path d="M7.5 7.5L2 4.5M7.5 7.5L4.5 2M2 11h5.5M11 2v5.5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-u',
  type: 'u',
  label: 'U-Shaped Stair',
  order: 3,
  drag: 'orient',
  hint: 'Click to place a U-shaped stair with a landing (drag to aim the first flight).',
  icon: I('<path d="M1.5 14.5V2h13v12.5h-5V6.5h-3v8z"/><path d="M1.5 11h5M1.5 8h5M9.5 11h5M9.5 8h5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-spiral',
  type: 'spiral',
  label: 'Spiral Stair',
  order: 4,
  drag: 'orient',
  hint: 'Click to place a spiral stair centred at the pointer (drag to aim the first tread).',
  icon: I('<circle cx="8" cy="8" r="6.5"/><circle cx="8" cy="8" r="1.2"/><path d="M8 1.5v5.3M14.5 8H9.2M8 14.5V9.2M3.4 3.4l3.7 3.7" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-curved',
  type: 'curved',
  label: 'Curved Stair',
  order: 5,
  drag: 'orient',
  hint: 'Click at the bottom of a curved stair (drag to aim it).',
  icon: I('<path d="M2 14.5A12.5 12.5 0 0 1 14.5 2M6 14.5A8.5 8.5 0 0 1 14.5 6"/><path d="M2.6 10.5l3.9 1.2M4.3 7.2l3.4 2M6.8 4.6l2.6 2.9M10 2.7l1.4 3.6" stroke-width="0.9"/>'),
});

stairTool({
  id: 'ramp',
  type: 'ramp',
  label: 'Ramp',
  order: 10,
  drag: 'run',
  hint: 'Drag a ramp from its bottom toward its top (1:12), or click to place a 30-foot ramp.',
  icon: I('<rect x="4" y="1.5" width="8" height="13"/><path d="M8 12.5V4M5.8 6.2L8 4l2.2 2.2" stroke-width="1"/>'),
});

stairTool({
  id: 'landing',
  type: 'landing',
  label: 'Landing',
  order: 11,
  drag: 'rect',
  hint: 'Click to place a 39" landing, or drag a rectangle. Stairs that start or end on it connect to it.',
  icon: I('<rect x="2.5" y="2.5" width="11" height="11"/><path d="M2.5 13.5l11-11" stroke-width="0.7"/>'),
});
