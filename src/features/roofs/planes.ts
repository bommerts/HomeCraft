// The 'roofPlane' and 'ceilingPlane' entities (select by their lines, move,
// rotate, copy/paste, vertex handles) and the Roof Plane and Ceiling Plane
// tools [M p.835, p.857]: click and drag the baseline (or click its start and
// end), then click a point up the slope to set the plane's extent. Editing an
// automatic plane marks it as edited (Chief's Mark as Edited), so a rebuild
// can retain it.
//
// Ceiling Planes (plan.ceilingPlanes) are drawn the same way, along the
// inside of the bearing wall; their height formula gives the ceiling surface
// (the plane's underside), and they never take part in the roof.

import { getApp, type App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerEntityType, registerTool, type PropSection, type Tool, type ToolPointer } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { ROOF_COLOR } from './draw2d';
import { ccw, distToSegment, insideOrOn } from './poly';
import { pitchField, roofRaise, roofSettings, verticalThickness } from './types';

export type PlaneKind = 'roof' | 'ceiling';

interface KindInfo {
  type: 'roofPlane' | 'ceilingPlane';
  key: 'roofPlanes' | 'ceilingPlanes';
  prefix: string;
  title: string;
}

export const PLANE_KINDS: Record<PlaneKind, KindInfo> = {
  roof: { type: 'roofPlane', key: 'roofPlanes', prefix: 'rp', title: 'Roof Plane' },
  ceiling: { type: 'ceilingPlane', key: 'ceilingPlanes', prefix: 'cp', title: 'Ceiling Plane' },
};

export const planesOfKind = (d: PlanData, kind: PlaneKind): RoofPlane[] => d[PLANE_KINDS[kind].key] ?? [];
export const findPlane = (d: PlanData, id: string): RoofPlane | undefined => (d.roofPlanes ?? []).find((p) => p.id === id);
export const findCeilingPlane = (d: PlanData, id: string): RoofPlane | undefined => (d.ceilingPlanes ?? []).find((p) => p.id === id);
const findOf = (kind: PlaneKind) => (d: PlanData, id: string): RoofPlane | undefined => planesOfKind(d, kind).find((p) => p.id === id);

const PREVIEW = '#2f7de1';

let notifyQueued = false;

function notifyAutoOff(): void {
  if (notifyQueued) return;
  notifyQueued = true;
  setTimeout(() => {
    notifyQueued = false;
    try {
      getApp().ui.toast('Auto Rebuild Roofs is now off so your change is kept. Build > Roof > Build Roof rebuilds the roof.');
    } catch {
      // No UI (tests).
    }
  }, 0);
}

/**
 * Chief's Mark as Edited: an automatic plane the user changed stops being
 * replaced by rebuilds (Retain Edited Roof Planes keeps it). Planes cannot be
 * edited while Auto Rebuild Roofs is on [M p.827], so that is turned off.
 */
export function markEdited(d: PlanData, p: RoofPlane): void {
  if (!p.auto) return;
  p.auto = false;
  p.edited = true;
  if (roofSettings(d.settings).autoRoof) {
    d.settings.autoRoof = false;
    notifyAutoOff();
  }
}

/** Commit an edit to one roof (or ceiling) plane; an automatic roof plane is marked as edited. */
export function editPlane(app: App, id: string, fn: (p: RoofPlane, d: PlanData) => void, keepAuto = false): void {
  app.store.commit((d) => {
    const p = findPlane(d, id) ?? findCeilingPlane(d, id);
    if (!p) return;
    fn(p, d);
    if (!keepAuto) markEdited(d, p);
  });
}

const rotatePt = (p: Vec2, c: number, s: number, about: Vec2): Vec2 => {
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

function registerPlaneEntity(kind: PlaneKind): void {
  const info = PLANE_KINDS[kind];
  const find = findOf(kind);
  const setList = (d: PlanData, list: RoofPlane[]): void => {
    d[info.key] = list;
  };
  registerEntityType({
    id: info.type,
    title: (app, id) => (find(app.store.data, id)?.auto ? `${info.title} (automatic)` : info.title),
    exists: (app, id) => {
      const p = find(app.store.data, id);
      return !!p && !p.dormerId;
    },
    levelOf: (app, id) => find(app.store.data, id)?.levelId,
    remove(d, id) {
      const p = find(d, id);
      if (!p) return;
      setList(
        d,
        planesOfKind(d, kind).filter((x) => x.id !== id),
      );
      if (p.auto && roofSettings(d.settings).autoRoof) {
        d.settings.autoRoof = false;
        notifyAutoOff();
      }
    },
    translate(d, id, delta, moving) {
      const p = find(d, id);
      if (!p) return;
      p.outline = p.outline.map((q) => add(q, delta));
      p.baseA = add(p.baseA, delta);
      p.baseB = add(p.baseB, delta);
      if (p.holes) p.holes = p.holes.map((h) => h.map((q) => add(q, delta)));
      if (p.cutouts) p.cutouts = p.cutouts.map((h) => h.map((q) => add(q, delta)));
      // Moving it with its walls keeps an automatic plane automatic.
      if (!moving.some((r) => r.type === 'wall')) markEdited(d, p);
      if (kind !== 'roof') return;
      for (const s of d.skylights ?? []) if (s.planeId === id && moving.every((r) => r.id !== s.id)) s.center = add(s.center, delta);
      for (const m of d.dormers ?? []) if (m.planeId === id && moving.every((r) => r.id !== m.id)) m.at = add(m.at, delta);
    },
    rotate(d, id, angle, about) {
      const p = find(d, id);
      if (!p) return;
      const c = Math.cos(angle);
      const s = Math.sin(angle);
      p.outline = p.outline.map((q) => rotatePt(q, c, s, about));
      p.baseA = rotatePt(p.baseA, c, s, about);
      p.baseB = rotatePt(p.baseB, c, s, about);
      p.up = { x: p.up.x * c - p.up.y * s, y: p.up.x * s + p.up.y * c };
      if (p.cutouts) p.cutouts = p.cutouts.map((h) => h.map((q) => rotatePt(q, c, s, about)));
    },
    copy(app, id) {
      const p = find(app.store.data, id);
      return p ? { plane: JSON.parse(JSON.stringify(p)) as RoofPlane, surface: app.store.data.materials[`${id}:surface`] ?? null } : null;
    },
    paste(d, data, levelId, delta) {
      const src = data as { plane?: RoofPlane; surface?: string | null };
      if (!src?.plane) return null;
      const p = src.plane;
      const elev = (id: string): number => d.levels.find((l) => l.id === id)?.elevation ?? 0;
      const id = newId(info.prefix);
      const moved: RoofPlane = {
        ...p,
        id,
        levelId,
        auto: false,
        outline: p.outline.map((q) => add(q, delta)),
        baseA: add(p.baseA, delta),
        baseB: add(p.baseB, delta),
        baseHeight: p.baseHeight + elev(levelId) - elev(p.levelId),
      };
      delete moved.holes;
      delete moved.dormerId;
      delete moved.edited;
      setList(d, [...planesOfKind(d, kind), moved]);
      if (src.surface) d.materials[`${id}:surface`] = src.surface;
      return id;
    },
    handles(app, id) {
      const p = find(app.store.data, id);
      if (!p) return [];
      return p.outline.map((q, i) => ({
        p: { ...q },
        kind: 'corner' as const,
        cursor: 'crosshair',
        drag: (a: App) => ({
          move(_pt: Vec2, e: ToolPointer) {
            const target = snapPlanePoint(a, e, null, kind);
            const x = find(a.store.data, id);
            if (!x) return;
            x.outline[i] = target;
            markEdited(a.store.data, x);
          },
        }),
      }));
    },
    overlay(app, id, d) {
      const p = find(app.store.data, id);
      if (!p) return;
      // The baseline (pivot of the pitch) with a tick pointing up the slope.
      const px = 1 / Math.max(app.editor.zoom, 0.02);
      d.line(p.baseA, p.baseB, { color: PREVIEW, width: 2 });
      const m = scale(add(p.baseA, p.baseB), 0.5);
      d.line(m, add(m, scale(p.up, 14 * px)), { color: PREVIEW, width: 2 });
    },
    open(app) {
      app.ui.showPanel('properties');
    },
  });
}

registerPlaneEntity('roof');
registerPlaneEntity('ceiling');

// ---------------------------------------------------------------------------
// Snapping: roof planes snap to the outer faces of the building, ceiling
// planes to the inside faces of the rooms.

export function snapPlanePoint(app: App, e: ToolPointer, from: Vec2 | null, kind: PlaneKind = 'roof'): Vec2 {
  const tol = 10 / Math.max(app.editor.zoom, 0.01);
  const polys = kind === 'roof' ? app.store.footprints(app.levelId) : app.store.rooms(app.levelId).map((r) => r.inner);
  let best: Vec2 | null = null;
  let bestD = tol;
  for (const poly of polys) {
    for (const q of poly) {
      const dd = dist(q, e.p);
      if (dd < bestD) {
        best = { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
        bestD = dd;
      }
    }
  }
  if (best) return best;
  for (const poly of polys) {
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i];
      const b = poly[(i + 1) % poly.length];
      if (distToSegment(e.p, a, b) > tol * 0.8) continue;
      const u = norm(sub(b, a));
      const t = Math.round(dot(sub(e.p, a), u));
      return add(a, scale(u, Math.max(0, Math.min(dist(a, b), t))));
    }
  }
  return e.snap({ from, free: e.shift }).point;
}

/** @deprecated name kept for other modules: roof snapping. */
export const snapRoofPoint = (app: App, e: ToolPointer, from: Vec2 | null): Vec2 => snapPlanePoint(app, e, from, 'roof');

/** Outline of the plane being drawn: baseline a-b, extent to c, plus the eave overhang below the baseline. */
export function draftOutline(a: Vec2, b: Vec2, c: Vec2, overhang: number): { pts: Vec2[]; up: Vec2 } | null {
  if (dist(a, b) < 6) return null;
  let up = perp(norm(sub(b, a)));
  let ext = dot(sub(c, a), up);
  if (ext < 0) {
    up = scale(up, -1);
    ext = -ext;
  }
  if (ext < 6) return null;
  const down = scale(up, -overhang);
  return { pts: ccw([add(a, down), add(b, down), add(b, scale(up, ext)), add(a, scale(up, ext))]), up };
}

// ---------------------------------------------------------------------------
// Roof Plane and Ceiling Plane tools

interface DrawState {
  a: Vec2 | null;
  b: Vec2 | null;
  cursor: Vec2 | null;
  /** The mouse is down on the baseline's start (click-and-drag baseline). */
  dragging: boolean;
  asking: boolean;
}

function planeTool(kind: PlaneKind, def: Pick<Tool, 'id' | 'label' | 'order' | 'icon'>): Tool {
  const isRoof = kind === 'roof';
  const st: DrawState = { a: null, b: null, cursor: null, dragging: false, asking: false };
  const newPlane = { pitch: null as number | null, overhang: null as number | null };
  const reset = (app: App): void => {
    st.a = null;
    st.b = null;
    st.dragging = false;
    app.editor.updateStatus();
  };
  const finish = (app: App, c: Vec2): void => {
    if (!st.a || !st.b) return;
    const rs = roofSettings(app.store.data.settings);
    const pitch = newPlane.pitch ?? rs.roofPitch;
    const draft = draftOutline(st.a, st.b, c, isRoof ? newPlane.overhang ?? rs.eaveOverhang : 0);
    if (!draft) return;
    const level = app.level();
    const a = st.a;
    const b = st.b;
    let baseHeight: number;
    let thickness: number;
    if (isRoof) {
      // A baseline drawn over an existing roof starts at that roof's height (Chief's rule).
      const under = (app.store.data.roofPlanes ?? []).find((x) => x.levelId === level.id && insideOrOn(a, x.outline, 0.5));
      thickness = verticalThickness(rs.roofThickness, pitch);
      baseHeight = under ? roofHeightAt(under, a) : level.elevation + level.height + verticalThickness(rs.roofThickness, rs.roofPitch) + roofRaise(rs);
    } else {
      // A ceiling plane starts at the ceiling (top of plate) along the inside of the wall.
      thickness = verticalThickness(rs.rafterDepth, pitch);
      baseHeight = level.elevation + level.height;
    }
    const id = newId(PLANE_KINDS[kind].prefix);
    const plane: RoofPlane = {
      id,
      levelId: level.id,
      outline: draft.pts,
      baseA: { ...a },
      baseB: { ...b },
      up: draft.up,
      baseHeight: Math.round(baseHeight * 1e4) / 1e4,
      pitch,
      thickness: Math.round(thickness * 1e4) / 1e4,
      rafterDepth: rs.rafterDepth,
      framing: rs.roofFraming,
      auto: false,
    };
    if (isRoof) plane.material = rs.roofMaterial;
    app.store.commit((d) => {
      if (isRoof) d.roofPlanes = [...(d.roofPlanes ?? []), plane];
      else d.ceilingPlanes = [...(d.ceilingPlanes ?? []), plane];
    });
    reset(app);
  };
  /** Chief: roof planes cannot be drawn while Auto Rebuild Roofs is on; ask to turn it off. */
  const allowed = async (app: App): Promise<boolean> => {
    if (!isRoof || !roofSettings(app.store.data.settings).autoRoof) return true;
    if (st.asking) return false;
    st.asking = true;
    try {
      const ok = await app.ui.confirm('Roof planes cannot be drawn while Auto Rebuild Roofs is on. Turn off Auto Rebuild Roofs?', 'Turn Off');
      if (ok) app.store.commit((d) => (d.settings.autoRoof = false));
      return ok;
    } finally {
      st.asking = false;
    }
  };
  return {
    ...def,
    group: 'roof',
    menu: 'Build/Roof',
    hint: () =>
      !st.a
        ? isRoof
          ? 'Click and drag the roof plane’s baseline along the outer face of the bearing wall (or click its start, then its end).'
          : 'Click and drag the ceiling plane’s baseline along the inside of the bearing wall (or click its start, then its end).'
        : !st.b
          ? 'Click the end of the baseline.'
          : 'Click a point up the slope (the ridge edge) to set how far the plane extends. Esc cancels.',
    deactivate: (app) => reset(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        reset(app);
        return;
      }
      if (e.button !== 0) return;
      const p = snapPlanePoint(app, e, st.b ? null : st.a, kind);
      if (!st.a) {
        void allowed(app).then((ok) => {
          if (!ok) return;
          st.a = p;
          st.dragging = true;
          app.editor.updateStatus();
        });
        return;
      }
      if (!st.b) {
        if (dist(st.a, p) >= 6) st.b = p;
        st.dragging = false;
        app.editor.updateStatus();
        return;
      }
      finish(app, p);
    },
    pointerUp(app, e) {
      if (!st.dragging || !st.a || st.b) return;
      st.dragging = false;
      // Click-and-drag: releasing away from the start sets the baseline's end.
      const p = snapPlanePoint(app, e, st.a, kind);
      if (dist(st.a, p) >= 12) {
        st.b = p;
        app.editor.updateStatus();
      }
    },
    pointerMove(app, e) {
      st.cursor = snapPlanePoint(app, e, st.b ? null : st.a, kind);
    },
    keyDown(app, e) {
      if (e.key === 'Escape' && st.a) {
        reset(app);
        return true;
      }
      return false;
    },
    overlay(app, d: DrawingBuilder) {
      const c = st.cursor;
      if (c) d.circle(c, 3 / Math.max(app.editor.zoom, 0.02), { stroke: { color: PREVIEW, width: 1 } });
      if (!st.a || !c) return;
      if (!st.b) {
        d.line(st.a, c, { color: PREVIEW, width: 2 });
        return;
      }
      const rs = roofSettings(app.store.data.settings);
      const draft = draftOutline(st.a, st.b, c, isRoof ? newPlane.overhang ?? rs.eaveOverhang : 0);
      d.line(st.a, st.b, { color: PREVIEW, width: 2 });
      if (!draft) return;
      d.polygon(draft.pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: PREVIEW, width: 1, dash: [8, 4] } });
      const m = scale(add(st.a, st.b), 0.5);
      d.line(m, add(m, scale(draft.up, 30)), { color: ROOF_COLOR, width: 1 });
    },
    idleProps(app): PropSection[] {
      const rs = roofSettings(app.store.data.settings);
      const fields: PropSection['fields'] = [pitchField('Pitch', newPlane.pitch ?? rs.roofPitch, rs.pitchDegrees, (v) => (newPlane.pitch = v))];
      if (isRoof) fields.push({ kind: 'length', label: 'Eave overhang', value: newPlane.overhang ?? rs.eaveOverhang, min: 0, set: (v) => (newPlane.overhang = v) });
      fields.push({
        kind: 'button',
        label: 'Use Build Roof defaults',
        run: () => {
          newPlane.pitch = null;
          newPlane.overhang = null;
          app.ui.refreshPanels();
        },
      });
      return [{ title: isRoof ? 'New roof planes' : 'New ceiling planes', fields }];
    },
  };
}

registerTool(
  planeTool('roof', {
    id: 'roof-plane',
    label: 'Roof Plane',
    order: 30,
    icon: '<svg viewBox="0 0 16 16"><path d="M1.5 13.5h13L11 4.5H5z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 12V7m-2 2 2-2 2 2" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  }),
);

registerTool(
  planeTool('ceiling', {
    id: 'roof.ceilingPlane',
    label: 'Ceiling Plane',
    order: 33,
    icon: '<svg viewBox="0 0 16 16"><path d="M1.5 4.5h13L11 12.5H5z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>',
  }),
);
