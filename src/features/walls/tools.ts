// More of Chief's Wall family [M p.374–390]:
//   Straight Foundation Wall  concrete foundation walls (with footings) on any floor
//   Straight Half-Wall        a solid railing 36" high topped with a handrail
//   Curved Exterior / Interior / Foundation / Half-Wall
//   Polygon Shaped Room…      sides and size in a dialog, then click to place
//   Fix Wall Connections      joins wall ends that stop just short of a wall
// (Pony and Glass walls are wall types: features/wall-types adds those tools.)

import type { App } from '../../core/app';
import { closestOnSegment, cross, dist, dot, lineIntersect, norm, samePoint, sub, type Vec2 } from '../../core/geometry';
import { addWallPieces, requestWallMerge, type PlanData, type Wall } from '../../core/model';
import { registerCommand, registerTool } from '../../core/registry';
import { anchorOpenings, restoreOpenings } from './anchors';
import { chainTool } from './chain';
import { exteriorSettings, interiorSettings, lengthDimension, PREVIEW, wallHeight, wallThickness, type NewWallSettings } from './common';
import { curvedTool } from './curved';

const MENU = 'Build/Walls';

// ---------------------------------------------------------------------------
// Foundation walls and half-walls

/** Foundation Defaults: new foundation walls take the plan's foundation wall thickness (8" when there is none). */
function foundationDefaults(app: App): { thickness?: number } {
  const f = (app.store.data as { foundation?: { wallThickness?: number } }).foundation;
  return { thickness: typeof f?.wallThickness === 'number' && f.wallThickness > 0 ? f.wallThickness : 8 };
}

const foundationSettings: NewWallSettings = { thickness: null, height: null, kind: 'foundation', interior: false };

registerTool(
  chainTool({
    id: 'foundation-wall',
    label: 'Foundation Wall',
    order: 3,
    kind: 'foundation',
    settings: foundationSettings,
    defaults: foundationDefaults,
    menu: MENU,
    noun: 'a foundation wall',
    description: 'Draws concrete foundation walls with footings (Foundation Defaults). They can be drawn on any floor.',
    propsTitle: 'New foundation walls',
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="4" width="13" height="5" fill="currentColor" opacity=".55"/><rect x="0.5" y="9" width="15" height="3" fill="currentColor"/></svg>',
  }),
);

/** Half-Wall Defaults: a 36" solid railing, 4 1/2" thick (2x4 framing finished both sides). */
const halfDefaults = (): { thickness: number; height: number } => ({ thickness: 4.5, height: 36 });
const halfSettings: NewWallSettings = { thickness: null, height: null, kind: 'railing', interior: true };
const halfWallExtra = (): Partial<Wall> => ({ railStyle: 'solid' });

registerTool(
  chainTool({
    id: 'half-wall',
    label: 'Half-Wall',
    order: 6,
    kind: 'railing',
    settings: halfSettings,
    defaults: halfDefaults,
    menu: MENU,
    noun: 'a half-wall',
    description: 'Draws solid railings: walls 36" high topped with a handrail (Half-Wall Defaults).',
    propsTitle: 'New half-walls',
    extra: halfWallExtra,
    icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="8" width="13" height="5" fill="currentColor"/><rect x="1" y="6" width="14" height="1.8" rx=".5" fill="currentColor" opacity=".6"/></svg>',
  }),
);

// ---------------------------------------------------------------------------
// Curved walls

const curvedIcon = (w: number): string =>
  `<svg viewBox="0 0 16 16"><path d="M2 14 A 12 12 0 0 1 14 2" fill="none" stroke="currentColor" stroke-width="${w}"/></svg>`;

registerTool(
  curvedTool({
    id: 'curved-wall',
    label: 'Curved Exterior Wall',
    order: 30,
    kind: null,
    settings: exteriorSettings,
    menu: MENU,
    noun: 'a curved wall',
    description: 'Draws a curved wall: press at its start, drag to its end, then move to bend it and click.',
    icon: curvedIcon(3.2),
  }),
);
registerTool(
  curvedTool({
    id: 'curved-interior-wall',
    label: 'Curved Interior Wall',
    order: 31,
    kind: null,
    settings: interiorSettings,
    menu: MENU,
    noun: 'a curved interior wall',
    description: 'Draws a curved interior wall: press at its start, drag to its end, then move to bend it and click.',
    icon: curvedIcon(2),
  }),
);
registerTool(
  curvedTool({
    id: 'curved-foundation-wall',
    label: 'Curved Foundation Wall',
    order: 32,
    kind: 'foundation',
    settings: foundationSettings,
    defaults: foundationDefaults,
    menu: MENU,
    noun: 'a curved foundation wall',
    icon: curvedIcon(3.8),
  }),
);
registerTool(
  curvedTool({
    id: 'curved-half-wall',
    label: 'Curved Half-Wall',
    order: 34,
    kind: 'railing',
    settings: halfSettings,
    defaults: halfDefaults,
    menu: MENU,
    noun: 'a curved half-wall',
    extra: halfWallExtra,
    icon: curvedIcon(2.6),
  }),
);

// ---------------------------------------------------------------------------
// Polygon Shaped Room [M p.383]

export type PolygonBy = 'side' | 'corner' | 'flat';

export interface PolygonRoomSpec {
  sides: number;
  /** Define polygon by Side Length, Radius to Corner or Radius to Side. */
  by: PolygonBy;
  /** The side length or the radius. */
  size: number;
}

/** Corners (wall center lines) of a regular polygon centred at c, with a flat side at the bottom. */
export function polygonCorners(c: Vec2, spec: PolygonRoomSpec): Vec2[] {
  const n = Math.max(3, Math.min(64, Math.round(spec.sides)));
  const toCorner = spec.by === 'side' ? spec.size / (2 * Math.sin(Math.PI / n)) : spec.by === 'flat' ? spec.size / Math.cos(Math.PI / n) : spec.size;
  const r3 = (x: number): number => Math.round(x * 1000) / 1000;
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    // Plan y runs down: angle π/2 points down the screen.
    const t = Math.PI / 2 + Math.PI / n + (2 * Math.PI * i) / n;
    out.push({ x: r3(c.x + toCorner * Math.cos(t)), y: r3(c.y + toCorner * Math.sin(t)) });
  }
  return out;
}

const POLY_PREF = 'walls.polygonRoom';

/** The dialog's settings, kept between sessions (Chief saves them too). */
function polySpec(app: App): PolygonRoomSpec {
  const raw = app.prefs.get(POLY_PREF) as Partial<PolygonRoomSpec> | undefined;
  const sides = Number(raw?.sides);
  const size = Number(raw?.size);
  return {
    sides: Number.isFinite(sides) && sides >= 3 ? Math.min(64, Math.round(sides)) : 6,
    by: raw?.by === 'corner' || raw?.by === 'flat' || raw?.by === 'side' ? raw.by : 'side',
    size: Number.isFinite(size) && size >= 12 ? size : 120,
  };
}

const poly = { ready: false, at: null as Vec2 | null, asking: false };

/** The New Polygon Shaped Room dialog. Resolves true on OK. */
async function polygonDialog(app: App): Promise<boolean> {
  const spec = polySpec(app);
  const r = await app.ui.dialog({
    title: 'New Polygon Shaped Room',
    width: '400px',
    sections: [
      {
        title: 'Polygon',
        fields: [
          {
            kind: 'select',
            label: 'Define polygon by',
            value: spec.by,
            options: [
              { value: 'side', label: 'Side Length' },
              { value: 'corner', label: 'Radius to Corner' },
              { value: 'flat', label: 'Radius to Side' },
            ],
            set: (v) => (spec.by = v as PolygonBy),
          },
          { kind: 'number', label: 'Number of sides', value: spec.sides, min: 3, max: 64, step: 1, set: (v) => (spec.sides = Math.round(v)) },
          { kind: 'length', label: 'Side length or radius', value: spec.size, min: 12, set: (v) => (spec.size = v) },
          { kind: 'info', label: '', value: 'Measured to the walls’ center lines. Click OK, then click in the plan where the center of the room goes.' },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return false;
  app.prefs.set(POLY_PREF, { ...spec });
  return true;
}

function startPolygonRoom(app: App): void {
  poly.ready = false;
  if (poly.asking) return;
  poly.asking = true;
  void polygonDialog(app).then((ok) => {
    poly.asking = false;
    if (app.tool !== 'polygon-room') return;
    if (ok) {
      poly.ready = true;
      app.editor.updateStatus();
      app.editor.requestDraw();
    } else app.setTool('select');
  });
}

registerTool({
  id: 'polygon-room',
  label: 'Polygon Shaped Room',
  group: 'walls',
  menu: MENU,
  order: 12,
  description: 'Opens the New Polygon Shaped Room dialog; then click to place a room with regular sides.',
  icon: '<svg viewBox="0 0 16 16"><path d="M5 2.5h6l4 5.5-4 5.5H5L1 8z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>',
  hint: () => (poly.ready ? 'Click where the center of the polygon shaped room goes (Esc to stop).' : 'Specify the polygon shaped room.'),
  activate: (app) => startPolygonRoom(app),
  deactivate() {
    poly.ready = false;
    poly.at = null;
  },
  pointerMove(_app, e) {
    poly.at = e.snap({ walls: false, joints: false }).point;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      app.setTool('select');
      return;
    }
    if (!poly.ready) return;
    const pts = polygonCorners(e.snap({ walls: false, joints: false }).point, polySpec(app));
    const t = wallThickness(app, 'wall', exteriorSettings);
    const h = wallHeight(app, 'wall', exteriorSettings);
    app.store.commit((d) => {
      for (let i = 0; i < pts.length; i++) addWallPieces(d, app.levelId, pts[i], pts[(i + 1) % pts.length], t, h, {});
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
    if (!poly.ready || !poly.at) return;
    const pts = polygonCorners(poly.at, polySpec(app));
    const t = wallThickness(app, 'wall', exteriorSettings);
    d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: PREVIEW, planWidth: t } });
    lengthDimension(app, d, pts[1], pts[0], t);
  },
});

registerCommand({
  id: 'walls.polygonRoom',
  label: 'Polygon Shaped Room…',
  menu: MENU,
  order: 12,
  run: (app) => {
    if (app.tool === 'polygon-room') startPolygonRoom(app);
    else app.setTool('polygon-room');
  },
});

// ---------------------------------------------------------------------------
// Fix Wall Connections [M p.390]

const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/** Where a loose wall end could connect: a point, how far it is, and what else moves. */
interface Candidate {
  at: Vec2;
  d: number;
  /** Another wall's loose end that moves to the same point. */
  corner?: { o: Wall; end: 'a' | 'b' };
}

/** Does a wall end at p touch another wall (an end or a point along it)? */
function connected(walls: Wall[], w: Wall, p: Vec2): boolean {
  return walls.some((o) => o.id !== w.id && (samePoint(o.a, p) || samePoint(o.b, p) || closestOnSegment(p, o.a, o.b).d < 0.5));
}

/** Where the lines through two walls cross, or null when they are (nearly) parallel. */
function linesMeet(w: Wall, o: Wall): Vec2 | null {
  const p = lineIntersect(w.a, sub(w.b, w.a), o.a, sub(o.b, o.a));
  if (!p) return null;
  const sin = Math.abs((w.b.x - w.a.x) * (o.b.y - o.a.y) - (w.b.y - w.a.y) * (o.b.x - o.a.x)) / (dist(w.a, w.b) * dist(o.a, o.b) || 1);
  return sin > 0.05 ? p : null;
}

/** Does another wall carry wall o's line on from its end at p (o is one piece of a wall split where others tee in)? */
function carriedOn(walls: Wall[], o: Wall, p: Vec2): boolean {
  const u = norm(sub(p, samePoint(o.a, p) ? o.b : o.a));
  return walls.some((x) => {
    if (x.id === o.id) return false;
    const far = samePoint(x.a, p) ? x.b : samePoint(x.b, p) ? x.a : null;
    if (!far || dist(far, p) < 1e-6) return false;
    const v = norm(sub(far, p));
    return Math.abs(cross(u, v)) < 1e-4 && dot(u, v) > 0;
  });
}

/**
 * Join wall ends on a level that stop within `tol` (or the wall's
 * thickness) of another wall [M p.390]. Two loose ends meet where their
 * walls' lines cross (so both keep their angles), or at the other end; an
 * end short of (or past) a wall's side extends along its own wall to that
 * side (a T; also to the joint of a wall split at a T on its other side, as
 * older plans keep it). The wall it meets stays whole (Chief: only Add Break
 * divides walls), and collinear walls of one specification joined end to end
 * merge (Auto Merge Collinear Walls). Doors, windows and wall material
 * regions stay where they are. Call inside a commit. Returns the number of
 * wall ends connected.
 */
export function fixWallConnections(d: PlanData, levelId: string, tol = 6): number {
  let fixed = 0;
  const walls = d.walls.filter((w) => w.levelId === levelId);
  for (const w of walls) {
    for (const end of ['a', 'b'] as const) {
      const p = w[end];
      if (connected(walls, w, p)) continue;
      const other = w[end === 'a' ? 'b' : 'a'];
      const reach = Math.max(tol, w.thickness);
      const options: Candidate[] = [];
      const consider = (c: Candidate): void => {
        if (c.d <= reach && dist(c.at, other) >= 1) options.push(c);
      };
      for (const o of walls) {
        if (o.id === w.id) continue;
        // A loose end of another wall: meet at the crossing of the two lines.
        for (const oe of ['a', 'b'] as const) {
          const q = o[oe];
          if (dist(p, q) > reach || connected(walls, o, q)) continue;
          const x = linesMeet(w, o);
          if (x && dist(x, p) <= reach && dist(x, q) <= reach) consider({ at: r3(x), d: dist(p, q), corner: { o, end: oe } });
          else consider({ at: { ...q }, d: dist(p, q) });
        }
        // The side of another wall: extend (or trim) along this wall to it, also to the joint of a wall split there.
        const c = closestOnSegment(p, o.a, o.b);
        if (c.d > reach) continue;
        const along = (q: { t: number; point: Vec2 }): boolean => (q.t > 0 && q.t < 1) || ((q.t <= 0 || q.t >= 1) && carriedOn(walls, o, q.t <= 0 ? o.a : o.b));
        const x = linesMeet(w, o);
        const onSide = x ? closestOnSegment(x, o.a, o.b) : null;
        if (x && onSide && onSide.d < 0.01 && along(onSide)) consider({ at: r3(x), d: dist(p, x) });
        else if (along(c)) consider({ at: r3(c.point), d: c.d });
      }
      if (!options.length) continue;
      const b = options.reduce((m, c) => (c.d < m.d ? c : m));
      const anchors = anchorOpenings(d, b.corner ? [w.id, b.corner.o.id] : [w.id]);
      w[end] = b.at;
      if (b.corner) b.corner.o[b.corner.end] = { ...b.at };
      restoreOpenings(d, anchors);
      requestWallMerge(d, levelId, b.at, b.corner ? [w.id, b.corner.o.id] : [w.id]);
      fixed += 1;
    }
  }
  return fixed;
}

registerCommand({
  id: 'walls.fixConnections',
  label: 'Fix Wall Connections',
  menu: MENU,
  order: 60,
  run: (app) => {
    let n = 0;
    app.store.commit((d) => {
      n = fixWallConnections(d, app.levelId);
    });
    const floor = app.level().name;
    app.ui.toast(n ? `Connected ${n} wall end${n === 1 ? '' : 's'} on ${floor}.` : `All walls on ${floor} are connected.`, n ? 'success' : 'info');
  },
});
