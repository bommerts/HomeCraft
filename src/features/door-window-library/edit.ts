// Door and window editing in the plan, as in Chief Architect: the
// triangular swing handle of a hinged door sets its hinge side, swing
// direction and Swing Angle (snapping closed near 0° and to 90°) [M p.581],
// and the Show Open / Show Closed in 2D and 3D edit tools [M p.576].

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { wallDir, type Opening } from '../../core/model';
import { handleProviders, type PlanHandle } from '../../core/plan-handles';
import type { EntityRef } from '../../core/registry';
import { bayOperable } from './bays';
import { resolve, specFor } from './resolve';
import { traits } from './styles';

/** Families whose leaf swings on hinges (the swing handle sets the angle). */
const HINGED = new Set(['hinged', 'double', 'entry', 'shower']);

export interface SwingDrag {
  hingeAtB: boolean;
  swingRight: boolean;
  /** Plan swing angle, degrees (0 = closed). */
  angle: number;
}

/**
 * Where a door's swing goes when its handle is dragged to `p` (Chief: drag
 * along the path of the new arc). The hinge is the jamb whose arc (radius
 * = the leaf) passes nearest the pointer, preferring the current one; the
 * swing side is the side of the wall the pointer is on; the angle is the
 * leaf's angle from closed, snapping to closed below 6° and to 90° within 4°.
 */
export function swingDrag(o: Pick<Opening, 'offset' | 'width' | 'hingeAtB'>, wallA: Vec2, u: Vec2, p: Vec2, pair: boolean): SwingDrag {
  const n = perp(u);
  const center = add(wallA, scale(u, o.offset));
  const j0 = add(wallA, scale(u, o.offset - o.width / 2 + 0.75));
  const j1 = add(wallA, scale(u, o.offset + o.width / 2 - 0.75));
  const L = pair ? (o.width - 1.5) / 2 : o.width - 1.5;
  const across = dot(sub(p, center), n);
  const score = (j: Vec2, current: boolean): number => Math.abs(Math.hypot(p.x - j.x, p.y - j.y) - L) - (current ? L * 0.2 : 0);
  let hingeAtB = !!o.hingeAtB;
  if (pair) hingeAtB = dot(sub(p, center), u) > 0;
  else hingeAtB = score(j1, hingeAtB) < score(j0, !hingeAtB);
  const H = hingeAtB ? j1 : j0;
  const dir = hingeAtB ? scale(u, -1) : u;
  const v = sub(p, H);
  let angle = (Math.atan2(Math.abs(dot(v, n)), dot(v, dir)) * 180) / Math.PI;
  if (angle < 6) angle = 0;
  else if (Math.abs(angle - 90) < 4) angle = 90;
  else angle = Math.round(angle);
  return { hingeAtB, swingRight: across < 0, angle: Math.max(0, Math.min(pair ? 90 : 180, angle)) };
}

export function installSwingHandle(): void {
  const core = handleProviders.get('opening');
  handleProviders.set('opening', (app, id) => {
    const base = core?.(app, id) ?? [];
    const o = app.store.opening(id);
    const w = o && app.store.wall(o.wallId);
    // Chief: mulled units can't be resized and have no swing handle (their doors swing on their own).
    if (o?.mulled) return base.filter((h) => !h.secondary && h.kind !== 'edge');
    if (!o || !w || o.kind !== 'door') return base;
    const spec = specFor(o);
    if (!HINGED.has(spec.family)) return base;
    const r = resolve(o, spec);
    const u = wallDir(w);
    const n = perp(u);
    const side = o.swingRight ? -1 : 1;
    const pair = r.pair;
    const L = pair ? (o.width - 1.5) / 2 : o.width - 1.5;
    const hingeAtB = pair ? false : !!o.hingeAtB;
    const H = add(w.a, scale(u, hingeAtB ? o.offset + o.width / 2 - 0.75 : o.offset - o.width / 2 + 0.75));
    const dir = hingeAtB ? scale(u, -1) : u;
    const shown = r.showOpen2d ? r.openAngle : 0;
    const th = (Math.max(14, Math.min(166, shown)) * Math.PI) / 180;
    const at = add(add(H, scale(dir, L * 0.82 * Math.cos(th))), scale(n, side * (w.thickness / 2 + L * 0.82 * Math.sin(th))));
    const handle: PlanHandle = {
      p: at,
      kind: 'corner',
      secondary: true,
      drag: (a) => ({
        move(p) {
          const d = a.store.data;
          const x = d.openings.find((q) => q.id === id);
          const xw = x && d.walls.find((q) => q.id === x.wallId);
          if (!x || !xw) return;
          const s = swingDrag(x, xw.a, wallDir(xw), p, pair);
          if (!pair) {
            if (s.hingeAtB) x.hingeAtB = true;
            else delete x.hingeAtB;
          }
          if (s.swingRight) x.swingRight = true;
          else delete x.swingRight;
          x.openAngle = s.angle;
          if (x.showOpen2d === false && s.angle > 0) x.showOpen2d = true;
        },
      }),
    };
    return [...base.filter((h) => !h.secondary), handle];
  });
}

// ---------------------------------------------------------------------------
// Show Open / Show Closed edit tools

const openingsOf = (app: App, refs: EntityRef[]): Opening[] =>
  refs
    .filter((r) => r.type === 'opening')
    .map((r) => app.store.data.openings.find((o) => o.id === r.id))
    .filter((o): o is Opening => !!o);

/** Doors and operable windows (not hung windows in plan: Chief can't draw those open). */
function canOpen(o: Opening, view: '2d' | '3d'): boolean {
  const fam = specFor(o).family;
  if (traits.isDoor(fam)) return fam !== 'fixed-door';
  // Bays, boxes and bows: when a component window opens (casements also in plan).
  if (traits.projects(fam)) return bayOperable(fam, resolve(o), view);
  if (view === '2d') return fam === 'casement' || fam === 'awning' || fam === 'hopper' || fam === 'win-sliding';
  return fam === 'casement' || fam === 'awning' || fam === 'hopper' || fam === 'win-sliding' || fam === 'single-hung' || fam === 'double-hung';
}

function setShown(app: App, refs: EntityRef[], key: 'showOpen2d' | 'showOpen3d', open: boolean): void {
  const ids = openingsOf(app, refs)
    .filter((o) => canOpen(o, key === 'showOpen2d' ? '2d' : '3d'))
    .map((o) => o.id);
  if (!ids.length) return;
  app.store.commit((d) => {
    for (const id of ids) {
      const x = d.openings.find((q) => q.id === id);
      if (!x) continue;
      x[key] = open;
      if (!open) continue;
      // Something to see when opened: a swing at 0° gets its usual angle, a slider at 0% opens halfway.
      const r = resolve(x);
      const fam = r.spec.family;
      const swinging = traits.swings(fam) || fam === 'casement' || fam === 'awning' || fam === 'hopper';
      if (swinging && r.openAngle === 0) x.openAngle = fam === 'bifold' ? 30 : fam === 'awning' || fam === 'hopper' ? 30 : 90;
      if (!swinging && r.openPct === 0) x.openPct = 50;
    }
  });
}

const VIEWS = { '2d': ['plan'], '3d': ['3d'] } as const;
for (const [view, key, label, open, order] of [
  ['2d', 'showOpen2d', 'Show Open in 2D', true, 222],
  ['2d', 'showOpen2d', 'Show Closed in 2D', false, 223],
  ['3d', 'showOpen3d', 'Show Open in 3D', true, 224],
  ['3d', 'showOpen3d', 'Show Closed in 3D', false, 225],
] as const) {
  registerEditTool({
    id: `dwl.${open ? 'showOpen' : 'showClosed'}${view === '2d' ? '2d' : '3d'}`,
    label,
    order,
    types: ['opening'],
    views: [...VIEWS[view]],
    description: `${label}: the selected doors and windows (their ${view === '2d' ? 'plan' : '3D'} display).`,
    appliesTo: (app, refs) => openingsOf(app, refs).some((o) => canOpen(o, view)),
    // Offer the one that changes something: Show Open when any is shown closed, and the reverse.
    enabled: (app, refs) => openingsOf(app, refs).some((o) => canOpen(o, view) && resolve(o)[key] !== open),
    run: (app, refs) => setShown(app, refs, key, open),
  });
}
