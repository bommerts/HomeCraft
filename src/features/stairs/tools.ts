// Stair tools (toolbar group "Stairs", menu Build > Stairs) [M p.775-780]:
//   Draw Stairs       — drag from the bottom toward the top (Alt: drag a
//                       stair going down, DN, from this floor); a click
//                       places a full-height stair facing the preview's way.
//                       Treads never get shallower than the code minimum: a
//                       short drag makes a longer stair, not a steep one.
//   Straight Stairs   — the preview follows the pointer; a click places a
//                       stair up to the next floor, or, near the low side of
//                       a landing, a stair up to that landing.
//   L-Shaped, U-Shaped — the New Shaped Staircase dialog (direction, winders,
//                       gap, split landing) opens with the tool; a click
//                       places the stair, its landing snapping into a room
//                       corner near the pointer (drag to aim the first flight).
//   Winder, Spiral, Curved stairs — click to place (drag to aim).
//   Ramp              — drag its length (1:12); a click places a 30' ramp.
//   Landing           — click for a 39" square; drag a rectangle.
// Stairs snap their sides to nearby wall faces (Ctrl: no snapping); edges
// against a wall get no railing. R rotates the preview by 90°.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { cross, dist, dot, norm, sub, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerTool, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { drawStairSymbol } from './draw2d';
import { riserSummary, rotationOf } from './entity';
import { fitRun, landingHeight, riseRunIssues, stairInfo, stairsOn, startPoint } from './heights';
import { footprint, layoutBounds, stairFrame, toLocal, toPlan } from './layout';
import { RAIL_STYLE_LABELS, TYPE_LABELS, bestFitRisers, clampStair, isTurning, makeStair, stairDefaults, type RailStyle, type Stair, type StairType } from './model';
import { isGuardingWall } from './railsides';

// ---------------------------------------------------------------------------
// Settings for new stairs (shared by the stair tools; start from plan defaults)

interface NewStairSettings {
  width: Partial<Record<StairType, number>>;
  tread: number | null;
  rails: 'both' | 'left' | 'right' | 'none';
  railStyle: RailStyle | null;
}

const settings: NewStairSettings = { width: {}, tread: null, rails: 'both', railStyle: null };

/** Chief's New Shaped Staircase dialog settings (global, kept between sessions). */
export interface ShapedSettings {
  /** Default Direction going up: clockwise = turning right. */
  turn: 'left' | 'right';
  winders: boolean;
  gap: number;
  splitLanding: boolean;
  onlyOnDoubleClick: boolean;
}

const SHAPED_KEY = 'stairs.newShaped';
const SHAPED_DEFAULTS: ShapedSettings = { turn: 'right', winders: false, gap: 4, splitLanding: false, onlyOnDoubleClick: false };

export function shapedSettings(app: App): ShapedSettings {
  const raw = app.prefs.get(SHAPED_KEY) as Partial<ShapedSettings> | undefined;
  const s = { ...SHAPED_DEFAULTS, ...(raw && typeof raw === 'object' ? raw : {}) };
  if (s.turn !== 'left') s.turn = 'right';
  if (!(typeof s.gap === 'number' && s.gap >= 0 && s.gap <= 120)) s.gap = SHAPED_DEFAULTS.gap;
  return s;
}

function setShaped(app: App, patch: Partial<ShapedSettings>): void {
  app.prefs.set(SHAPED_KEY, { ...shapedSettings(app), ...patch });
}

/** A new stair for the tools: plan defaults plus the tool settings. */
function newStair(app: App, type: StairType, at: Vec2, rotation: number): Stair {
  const shaped = shapedSettings(app);
  const s = makeStair(app.store.data, type, 'preview', app.levelId, Math.round(at.x * 1000) / 1000, Math.round(at.y * 1000) / 1000, rotation);
  const w = settings.width[type];
  if (w) s.width = w;
  if (settings.tread && type !== 'ramp' && type !== 'landing' && type !== 'spiral') s.tread = settings.tread;
  if (settings.railStyle) s.railStyle = settings.railStyle;
  if (isTurning(s) && type !== 'spiral' && type !== 'curved') s.turn = shaped.turn;
  if (type === 'u') {
    s.gap = shaped.gap;
    if (shaped.splitLanding) s.splitLanding = true;
  }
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
 * Edges that end up against a wall lose their railing by themselves
 * (railings are per section, see railsides.ts); open sides keep theirs.
 */
export function snapToWalls(app: App, s: Stair, axes: 'x' | 'xy'): Stair {
  const d = app.store.data;
  const info = stairInfo(d, s);
  const { L, f } = info;
  const tol = Math.min(18, Math.max(2, 14 / Math.max(app.editor.zoom, 0.01)));
  const b = layoutBounds(L);
  const centre = toPlan(f, { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
  const best: { x: number | null; y: number | null } = { x: null, y: null };
  const walls = app.store.wallsOn(s.levelId).filter(isGuardingWall);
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
          if (best.x === null || Math.abs(o) < Math.abs(best.x)) best.x = o;
        } else if (axes === 'xy' && Math.abs(dot(wn, f.fwd)) > 0.99) {
          const o = dot(along, f.fwd);
          if (best.y === null || Math.abs(o) < Math.abs(best.y)) best.y = o;
        }
      }
    }
  }
  const out = { ...s };
  for (const [off, axis] of [
    [best.x, f.right],
    [best.y, f.fwd],
  ] as const) {
    if (off === null) continue;
    out.x = Math.round((out.x + axis.x * off) * 1000) / 1000;
    out.y = Math.round((out.y + axis.y * off) * 1000) / 1000;
  }
  return out;
}

/** A wall face near a point, seen from the room side. */
interface Face {
  /** Unit vector from the point toward the wall (into it). */
  toward: Vec2;
  /** Distance from the point to the face. */
  d: number;
  /** A point on the face line. */
  on: Vec2;
}

function facesNear(app: App, levelId: string, p: Vec2, reach: number): Face[] {
  const out: Face[] = [];
  for (const w of app.store.wallsOn(levelId)) {
    if (!isGuardingWall(w)) continue;
    const len = dist(w.a, w.b);
    if (len < 1) continue;
    const u = norm(sub(w.b, w.a));
    const t = dot(sub(p, w.a), u);
    if (t < -6 || t > len + 6) continue;
    const n = { x: -u.y, y: u.x };
    const sd = dot(sub(p, w.a), n);
    const side = sd >= 0 ? 1 : -1;
    const d = Math.abs(sd) - w.thickness / 2;
    if (d < 0 || d > reach) continue;
    const toward = { x: -n.x * side, y: -n.y * side };
    out.push({ toward, d, on: { x: p.x + toward.x * d, y: p.y + toward.y * d } });
  }
  return out;
}

/**
 * L- and U-shaped stairs moved into a room corner [M p.780]: the landing goes
 * into the corner and the stair keeps its Default Direction. Null when the
 * pointer is not near two perpendicular walls.
 */
export function cornerPlacement(app: App, s: Stair, p: Vec2): Stair | null {
  if (s.type !== 'l' && s.type !== 'u' && s.type !== 'winder') return null;
  const faces = facesNear(app, s.levelId, p, Math.max(24, s.width));
  let pair: [Face, Face] | null = null;
  for (let i = 0; i < faces.length; i++) {
    for (let j = i + 1; j < faces.length; j++) {
      if (Math.abs(dot(faces[i].toward, faces[j].toward)) > 0.02) continue;
      if (!pair || faces[i].d + faces[j].d < pair[0].d + pair[1].d) pair = [faces[i], faces[j]];
    }
  }
  if (!pair) return null;
  const [A, B] = pair;
  const right = s.turn === 'left';
  // Turning right the landing's outer corner is on the climber's left and ahead (local -x, +y); turning left, right and ahead.
  const pick = (side: Face, ahead: Face): { fwd: Vec2; rgt: Vec2 } | null => {
    const fwd = ahead.toward;
    const rgt = { x: -fwd.y, y: fwd.x };
    const want = right ? side.toward : { x: -side.toward.x, y: -side.toward.y };
    return dot(rgt, want) > 0.9 ? { fwd, rgt } : null;
  };
  const o = pick(A, B) ?? pick(B, A);
  if (!o) return null;
  const out: Stair = { ...s, rotation: rotationOf(o.fwd), x: 0, y: 0 };
  const L = stairInfo(app.store.data, out).L;
  const b = layoutBounds(L);
  const local = { x: right ? b.maxX : b.minX, y: b.maxY };
  // The corner of the two faces.
  const C = {
    x: p.x + A.toward.x * A.d + B.toward.x * B.d,
    y: p.y + A.toward.y * A.d + B.toward.y * B.d,
  };
  const off = toPlan(stairFrame(out), local);
  out.x = Math.round((C.x - off.x) * 1000) / 1000;
  out.y = Math.round((C.y - off.y) * 1000) / 1000;
  return out;
}

/**
 * Straight Stairs near the low side of a landing: a stair whose top meets the
 * landing's nearest edge, centred on the pointer. Null when no landing is
 * within a few feet.
 */
function stairUpToLanding(app: App, base: Stair, p: Vec2): Stair | null {
  const d = app.store.data;
  let best: { D: number; top: Vec2; inward: Vec2; h: number } | null = null;
  for (const l of stairsOn(d, app.levelId)) {
    if (l.type !== 'landing') continue;
    const f = stairFrame(l);
    const q = toLocal(f, p);
    const hw = l.width / 2;
    const hl = (l.length ?? l.width) / 2;
    if (Math.abs(q.x) <= hw && Math.abs(q.y) <= hl) continue;
    // The edge the pointer faces.
    const edges = [
      { n: { x: 0, y: -1 }, D: -q.y - hl, half: hw, mid: { x: 0, y: -hl } },
      { n: { x: 0, y: 1 }, D: q.y - hl, half: hw, mid: { x: 0, y: hl } },
      { n: { x: -1, y: 0 }, D: -q.x - hw, half: hl, mid: { x: -hw, y: 0 } },
      { n: { x: 1, y: 0 }, D: q.x - hw, half: hl, mid: { x: hw, y: 0 } },
    ];
    for (const e of edges) {
      if (e.D < 0 || e.D > 60) continue;
      const along = { x: Math.abs(e.n.y), y: Math.abs(e.n.x) };
      let t = dot(sub(q, e.mid), along);
      if (Math.abs(t) > e.half) continue;
      if (best && best.D <= e.D) continue;
      // Keep the whole stair width on the landing's edge.
      const room = Math.max(0, e.half - base.width / 2);
      t = Math.max(-room, Math.min(room, t));
      const toPl = (v: Vec2): Vec2 => ({ x: f.right.x * v.x + f.fwd.x * v.y, y: f.right.y * v.x + f.fwd.y * v.y });
      best = { D: e.D, top: toPlan(f, { x: e.mid.x + along.x * t, y: e.mid.y + along.y * t }), inward: toPl({ x: -e.n.x, y: -e.n.y }), h: landingHeight(d, l) };
    }
  }
  if (!best) return null;
  const s: Stair = { ...base, rotation: rotationOf(best.inward) };
  const def = stairDefaults(d);
  const n = s.risers ?? bestFitRisers(best.h, def.targetRiser, def.maxRiser);
  const run = Math.max(1, n - 1) * s.tread;
  s.x = Math.round((best.top.x - best.inward.x * run) * 1000) / 1000;
  s.y = Math.round((best.top.y - best.inward.y * run) * 1000) / 1000;
  return s;
}

// ---------------------------------------------------------------------------
// New Shaped Staircase dialog

/** Chief's New Shaped Staircase dialog for the L- and U-Shaped Stairs tools. */
export async function newShapedDialog(app: App, kind: 'l' | 'u'): Promise<boolean> {
  const before = shapedSettings(app);
  const cur = { ...before };
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Default Direction',
      value: cur.turn,
      options: [
        { value: 'right', label: 'Clockwise' },
        { value: 'left', label: 'Counterclockwise' },
      ],
      set: (v) => (cur.turn = v === 'left' ? 'left' : 'right'),
    },
  ];
  if (kind === 'l') fields.push({ kind: 'checkbox', label: 'Make Winders', value: cur.winders, set: (v) => (cur.winders = v) });
  if (kind === 'u') {
    fields.push(
      { kind: 'length', label: 'Gap', value: cur.gap, min: 0, max: 120, set: (v) => (cur.gap = v) },
      { kind: 'checkbox', label: 'Split Landing', value: cur.splitLanding, set: (v) => (cur.splitLanding = v) },
    );
  }
  fields.push(
    {
      kind: 'custom',
      render(el) {
        const div = document.createElement('div');
        div.className = 'stair-note muted';
        div.textContent = 'The direction applies when the stairs are not placed against a wall. Moving the pointer into a room corner puts the landing there.';
        el.append(div);
      },
    },
    { kind: 'checkbox', label: 'Only Show This Dialog on Double Click', value: cur.onlyOnDoubleClick, set: (v) => (cur.onlyOnDoubleClick = v) },
  );
  const res = await app.ui.dialog({
    title: 'New Shaped Staircase',
    width: '420px',
    sections: [{ title: kind === 'l' ? 'L-Shaped Stairs' : 'U-Shaped Stairs', fields }],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (res !== 'ok') return false;
  setShaped(app, cur);
  return true;
}

// ---------------------------------------------------------------------------
// Tool factory

/** run: drag a length; orient: click, drag to aim; rect: drag a rectangle; follow: click (the preview follows the pointer). */
type DragMode = 'run' | 'orient' | 'rect' | 'follow';

interface ToolOpts {
  id: string;
  type: StairType;
  label: string;
  order: number;
  key?: string;
  icon: string;
  drag: DragMode;
  hint: string;
  /** Show the New Shaped Staircase dialog when the tool is chosen. */
  shaped?: 'l' | 'u';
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
    /** Drawing down (Alt held when the drag started). */
    downward: false,
    /** Ctrl: no snapping to walls. */
    free: false,
  };
  const reset = (): void => {
    st.down = null;
    st.preview = null;
    st.downward = false;
  };
  /** The type a tool makes now (L-Shaped with Make Winders makes winders). */
  const typeNow = (app: App): StairType => (o.shaped === 'l' && shapedSettings(app).winders ? 'winder' : o.type);
  /** The stair the tool would create now. */
  const build = (app: App): Stair | null => {
    const cur = st.cur;
    if (!cur) return null;
    const down = st.down;
    const dragged = !!down && dist(down, cur) >= 12;
    const type = typeNow(app);
    if (o.drag === 'rect' && down && dragged) {
      const s = newStair(app, type, cur, st.rotation);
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
      const run = Math.round(dist(down, cur));
      // Drawn down (Alt): the drag starts at the top, on this floor.
      const s = st.downward ? newStair(app, type, cur, rotationOf(sub(down, cur))) : newStair(app, type, down, rotationOf(sub(cur, down)));
      if (st.downward) s.down = true;
      if (type === 'ramp') s.length = run;
      // Draw Stairs keeps a code-sized tread: a short drag makes a longer stair, never a steep one.
      else fitRun(app.store.data, s, run, { minTread: stairDefaults(app.store.data).minTread });
      clampStair(s);
      if (st.downward) {
        // Keep the top (where the drag started) in place if the run grew.
        const L = stairInfo(app.store.data, s).L;
        const f = stairFrame(s);
        const len = L.top[0].y;
        s.x = Math.round((down.x - f.fwd.x * len) * 1000) / 1000;
        s.y = Math.round((down.y - f.fwd.y * len) * 1000) / 1000;
      }
      return st.free ? s : snapToWalls(app, s, 'x');
    }
    const rot = o.drag === 'orient' && down && dragged ? rotationOf(sub(cur, down)) : st.rotation;
    const at = o.drag === 'orient' && down ? down : cur;
    let s = newStair(app, type, at, rot);
    if (type === 'curved') {
      // The click is the bottom of the walkline; the stair's reference point is its arc centre.
      const sp = startPoint(s);
      s.x = Math.round((s.x + at.x - sp.x) * 1000) / 1000;
      s.y = Math.round((s.y + at.y - sp.y) * 1000) / 1000;
    }
    if (o.drag === 'follow' && !st.free) {
      const up = stairUpToLanding(app, s, cur);
      if (up) return up;
    }
    if (!st.free && !(o.drag === 'orient' && dragged)) {
      const corner = cornerPlacement(app, s, at);
      if (corner) return corner;
    }
    if (type !== 'landing' && !st.free) s = snapToWalls(app, s, type === 'straight' || type === 'ramp' ? 'x' : 'xy');
    return s;
  };
  const isDraw = o.drag === 'run' && o.type === 'straight';
  registerTool({
    id: o.id,
    label: o.label,
    group: 'stairs',
    menu: 'Build/Stairs',
    key: o.key,
    order: o.order,
    icon: o.icon,
    hint: () =>
      st.down
        ? `${st.downward ? 'Drawing down (DN). ' : ''}Release to place. Esc cancels.`
        : `${o.hint} R rotates 90°. Shift: 45°/90° only; Ctrl: any angle, no wall snapping.${isDraw ? ' Alt-drag draws stairs going down.' : ''}`,
    activate(app) {
      if (!o.shaped || shapedSettings(app).onlyOnDoubleClick) return;
      // Chief opens the New Shaped Staircase dialog with the tool; Cancel leaves the tool.
      void newShapedDialog(app, o.shaped).then((ok) => {
        if (!ok && app.tool === o.id) app.setTool('select');
        else {
          st.preview = build(app);
          app.ui.refreshPanels();
          app.editor.requestDraw();
        }
      });
    },
    deactivate: () => {
      reset();
      st.cur = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        reset();
        return;
      }
      st.free = e.ctrl;
      st.downward = isDraw && e.alt;
      st.cur = e.snap().point;
      st.down = st.cur;
      st.preview = build(app);
    },
    pointerMove(app, e) {
      st.free = e.ctrl;
      st.cur = st.down && o.drag !== 'rect' ? e.snap({ from: st.down, free: e.shift }).point : e.snap().point;
      st.preview = build(app);
    },
    pointerUp(app, e) {
      if (!st.down || e.button !== 0) return;
      st.free = e.ctrl;
      st.cur = o.drag !== 'rect' ? e.snap({ from: st.down, free: e.shift }).point : e.snap().point;
      const s = build(app);
      reset();
      if (s) commitStair(app, s);
      st.preview = build(app);
    },
    keyDown(app, e) {
      if (e.key === 'Escape' && st.down) {
        reset();
        return true;
      }
      if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey && !e.altKey && !st.down) {
        st.rotation = (st.rotation + (e.shiftKey ? -Math.PI / 2 : Math.PI / 2) + Math.PI * 2) % (Math.PI * 2);
        st.preview = build(app);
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
        if (st.down && st.cur && dist(st.down, st.cur) >= 12 && o.drag === 'run') {
          // The stair's real length (a short drag makes a longer stair).
          const a = s.down ? toPlan(info.f, { x: 0, y: info.L.top[0].y }) : { x: s.x, y: s.y };
          const b = s.down ? { x: s.x, y: s.y } : toPlan(info.f, { x: 0, y: info.L.top[0].y });
          lengthDimension(app, d, a, b, s.width + 8 * px);
        }
        const b = layoutBounds(info.L);
        const at = toPlan(info.f, { x: (b.minX + b.maxX) / 2, y: b.minY - 30 * px });
        const issues = riseRunIssues(app.store.data, info);
        const warn = issues.riser || issues.tread;
        d.text(at, `${TYPE_LABELS[s.type]}${s.down ? ' (down)' : ''} · ${riserSummary(info)}`, { px: 11, bold: true, color: warn ? '#c2412d' : '#2f7de1', bg: 'rgba(255,255,255,0.92)' });
      } catch (err) {
        console.error(err);
      }
    },
    idleProps: (app) => toolProps(app, typeNow(app), o.shaped),
  });
}

function toolProps(app: App, type: StairType, shaped?: 'l' | 'u'): PropSection[] {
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
  if (isTurning({ type }) && type !== 'spiral' && type !== 'curved') {
    fields.push({
      kind: 'select',
      label: 'Default Direction',
      value: shapedSettings(app).turn,
      options: [
        { value: 'right', label: 'Clockwise' },
        { value: 'left', label: 'Counterclockwise' },
      ],
      set: (v) => setShaped(app, { turn: v === 'left' ? 'left' : 'right' }),
    });
  }
  if (shaped) fields.push({ kind: 'button', label: 'New Shaped Staircase…', run: () => void newShapedDialog(app, shaped).then(refresh) });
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
  label: 'Draw Stairs',
  key: 's',
  order: 0,
  drag: 'run',
  hint: 'Drag from the bottom of the stair toward the top, or click to place a stair up to the next floor.',
  icon: I('<rect x="4" y="1.5" width="8" height="13"/><path d="M4 4.7h8M4 7.9h8M4 11.1h8" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-straight',
  type: 'straight',
  label: 'Straight Stairs',
  order: 0.5,
  drag: 'follow',
  hint: 'Click to place a stair up to the next floor; click just off a landing to run a stair up to it.',
  icon: I('<rect x="4" y="1.5" width="8" height="13"/><path d="M4 4.7h8M4 7.9h8M4 11.1h8" stroke-width="0.9"/><path d="M8 13V6" stroke-width="0.8"/>'),
});

stairTool({
  id: 'stair-l',
  type: 'l',
  label: 'L-Shaped Stairs',
  order: 1,
  drag: 'orient',
  shaped: 'l',
  hint: 'Click to place an L-shaped stair with a landing; move into a room corner to put the landing there (drag to aim the first flight).',
  icon: I('<path d="M2 14.5V2h12v5.5H7.5v7z"/><path d="M2 11h5.5M2 8h5.5M10 2v5.5M12 2v5.5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-winder',
  type: 'winder',
  label: 'Winder Stairs',
  order: 2,
  drag: 'orient',
  hint: 'Click to place an L-shaped stair with winder treads in the turn (drag to aim the first flight).',
  icon: I('<path d="M2 14.5V2h12v5.5H7.5v7z"/><path d="M7.5 7.5L2 4.5M7.5 7.5L4.5 2M2 11h5.5M11 2v5.5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-u',
  type: 'u',
  label: 'U-Shaped Stairs',
  order: 3,
  drag: 'orient',
  shaped: 'u',
  hint: 'Click to place a U-shaped stair with a landing; move into a room corner to put the landing there (drag to aim the first flight).',
  icon: I('<path d="M1.5 14.5V2h13v12.5h-5V6.5h-3v8z"/><path d="M1.5 11h5M1.5 8h5M9.5 11h5M9.5 8h5" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-spiral',
  type: 'spiral',
  label: 'Spiral Stairs',
  order: 4,
  drag: 'orient',
  hint: 'Click to place a spiral stair centred at the pointer (drag to aim the first tread).',
  icon: I('<circle cx="8" cy="8" r="6.5"/><circle cx="8" cy="8" r="1.2"/><path d="M8 1.5v5.3M14.5 8H9.2M8 14.5V9.2M3.4 3.4l3.7 3.7" stroke-width="0.9"/>'),
});

stairTool({
  id: 'stair-curved',
  type: 'curved',
  label: 'Curved Stairs',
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
