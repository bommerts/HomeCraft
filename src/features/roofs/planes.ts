// The 'roofPlane' entity (select by its lines, move, rotate, copy/paste,
// vertex handles, properties) and the manual Roof Plane tool: click the
// baseline's start and end, then a point up the slope to set its extent.
// Editing an automatic plane makes it manual so a rebuild keeps it.

import { getApp, type App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, registerTool, type Field, type PropSection, type ToolPointer } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { formatArea, formatLength } from '../../core/units';
import { planeArea } from './analysis';
import { ROOF_COLOR } from './draw2d';
import { ccw, distToSegment, insideOrOn } from './poly';
import { roofSettings, verticalThickness } from './types';

export const findPlane = (d: PlanData, id: string): RoofPlane | undefined => (d.roofPlanes ?? []).find((p) => p.id === id);

const PREVIEW = '#2f7de1';

/** Commit an edit to one plane (any edit makes an automatic plane manual). */
export function editPlane(app: App, id: string, fn: (p: RoofPlane, d: PlanData) => void, keepAuto = false): void {
  app.store.commit((d) => {
    const p = findPlane(d, id);
    if (!p) return;
    fn(p, d);
    if (!keepAuto) p.auto = false;
  });
}

function notifyAutoOff(): void {
  setTimeout(() => {
    try {
      getApp().ui.toast('Automatic roof rebuilding is now off so your change is kept. Build > Roof > Rebuild Roof regenerates it.');
    } catch {
      // No UI (tests).
    }
  }, 0);
}

const rotatePt = (p: Vec2, c: number, s: number, about: Vec2): Vec2 => {
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

registerEntityType({
  id: 'roofPlane',
  title: (app, id) => (findPlane(app.store.data, id)?.auto ? 'Roof Plane (automatic)' : 'Roof Plane'),
  exists: (app, id) => {
    const p = findPlane(app.store.data, id);
    return !!p && !p.dormerId;
  },
  levelOf: (app, id) => findPlane(app.store.data, id)?.levelId,
  remove(d, id) {
    const p = findPlane(d, id);
    if (!p) return;
    d.roofPlanes = (d.roofPlanes ?? []).filter((x) => x.id !== id);
    if (p.auto && roofSettings(d.settings).autoRoof) {
      d.settings.autoRoof = false;
      notifyAutoOff();
    }
  },
  translate(d, id, delta, moving) {
    const p = findPlane(d, id);
    if (!p) return;
    p.outline = p.outline.map((q) => add(q, delta));
    p.baseA = add(p.baseA, delta);
    p.baseB = add(p.baseB, delta);
    if (p.holes) p.holes = p.holes.map((h) => h.map((q) => add(q, delta)));
    if (p.cutouts) p.cutouts = p.cutouts.map((h) => h.map((q) => add(q, delta)));
    // Moving it with its walls keeps an automatic plane automatic.
    if (!moving.some((r) => r.type === 'wall')) p.auto = false;
    for (const s of d.skylights ?? []) if (s.planeId === id && moving.every((r) => r.id !== s.id)) s.center = add(s.center, delta);
    for (const m of d.dormers ?? []) if (m.planeId === id && moving.every((r) => r.id !== m.id)) m.at = add(m.at, delta);
  },
  rotate(d, id, angle, about) {
    const p = findPlane(d, id);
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
    const p = findPlane(app.store.data, id);
    return p ? { plane: JSON.parse(JSON.stringify(p)) as RoofPlane, surface: app.store.data.materials[`${id}:surface`] ?? null } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { plane?: RoofPlane; surface?: string | null };
    if (!src?.plane) return null;
    const p = src.plane;
    const elev = (id: string): number => d.levels.find((l) => l.id === id)?.elevation ?? 0;
    const id = newId('rp');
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
    d.roofPlanes = [...(d.roofPlanes ?? []), moved];
    if (src.surface) d.materials[`${id}:surface`] = src.surface;
    return id;
  },
  handles(app, id) {
    const p = findPlane(app.store.data, id);
    if (!p) return [];
    return p.outline.map((q, i) => ({
      p: { ...q },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(_pt: Vec2, e: ToolPointer) {
          const target = snapRoofPoint(a, e, null);
          const x = findPlane(a.store.data, id);
          if (!x) return;
          x.outline[i] = target;
          x.auto = false;
        },
      }),
    }));
  },
  overlay(app, id, d) {
    const p = findPlane(app.store.data, id);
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

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'roofPlane',
  type: 'roofPlane',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const p = findPlane(app.store.data, ref.id);
    if (!p) return null;
    const rs = roofSettings(app.store.data.settings);
    const elev = app.store.elevation(p.levelId);
    const sec = Math.sqrt(1 + (p.pitch / 12) ** 2);
    const ridge = Math.max(...p.outline.map((q) => roofHeightAt(p, q)));
    const surfaceKey = `${p.id}:surface`;
    const fields: Field[] = [
      {
        kind: 'number',
        label: 'Pitch',
        value: Math.round(p.pitch * 1000) / 1000,
        min: 0,
        max: 48,
        step: 0.5,
        unit: '/12',
        set: (v) =>
          editPlane(app, p.id, (x) => {
            const perpT = x.thickness / Math.sqrt(1 + (x.pitch / 12) ** 2);
            x.pitch = v;
            x.thickness = verticalThickness(perpT, v);
          }),
      },
      { kind: 'info', label: 'Angle', value: `${((Math.atan(p.pitch / 12) * 180) / Math.PI).toFixed(1)}°` },
      { kind: 'length', label: 'Baseline height', value: p.baseHeight - elev, set: (v) => editPlane(app, p.id, (x) => (x.baseHeight = elev + v)) },
      { kind: 'info', label: 'Highest point', value: formatLength(ridge - elev) },
      {
        kind: 'length',
        label: 'Thickness',
        value: p.thickness / sec,
        min: 0.5,
        set: (v) => editPlane(app, p.id, (x) => (x.thickness = verticalThickness(v, x.pitch))),
      },
      {
        kind: 'material',
        label: 'Roofing',
        value: app.store.data.materials[surfaceKey] ?? p.material ?? rs.roofMaterial,
        set: (v) =>
          app.store.commit((d) => {
            if (v) d.materials[surfaceKey] = v;
            else delete d.materials[surfaceKey];
          }),
      },
      { kind: 'info', label: 'Surface area', value: formatArea(planeArea(p)) },
      { kind: 'info', label: 'Kind', value: p.auto ? 'Automatic (rebuilt with the walls)' : 'Manual' },
    ];
    if (p.auto) fields.push({ kind: 'button', label: 'Make manual', run: () => editPlane(app, p.id, () => {}) });
    fields.push({ kind: 'button', label: 'Delete roof plane', danger: true, run: () => app.editor.deleteSelection() });
    return [{ title: 'Roof Plane', order: 0, fields }];
  },
});

// ---------------------------------------------------------------------------
// Snapping for roof drawing: outer faces of the building first.

export function snapRoofPoint(app: App, e: ToolPointer, from: Vec2 | null): Vec2 {
  const tol = 10 / Math.max(app.editor.zoom, 0.01);
  const feet = app.store.footprints(app.levelId);
  let best: Vec2 | null = null;
  let bestD = tol;
  for (const poly of feet) {
    for (const q of poly) {
      const dd = dist(q, e.p);
      if (dd < bestD) {
        best = { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
        bestD = dd;
      }
    }
  }
  if (best) return best;
  for (const poly of feet) {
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

// ---------------------------------------------------------------------------
// Roof Plane tool

const newPlane = { pitch: null as number | null, overhang: null as number | null };
const st = { a: null as Vec2 | null, b: null as Vec2 | null, cursor: null as Vec2 | null };

function resetTool(app: App): void {
  st.a = null;
  st.b = null;
  app.editor.updateStatus();
}

/** Outline of the plane being drawn: baseline a-b, extent to c, plus the eave overhang below the baseline. */
function draftOutline(a: Vec2, b: Vec2, c: Vec2, overhang: number): { pts: Vec2[]; up: Vec2 } | null {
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

registerTool({
  id: 'roof-plane',
  label: 'Roof Plane',
  group: 'roof',
  menu: 'Build/Roof',
  order: 30,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 13.5h13L11 4.5H5z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 12V7m-2 2 2-2 2 2" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  hint: () =>
    !st.a
      ? 'Click the start of the roof plane’s baseline (usually the outer face of a wall).'
      : !st.b
        ? 'Click the end of the baseline.'
        : 'Click a point up the slope to set how far the plane extends. Esc cancels.',
  deactivate: (app) => resetTool(app),
  pointerDown(app, e) {
    if (e.button === 2) {
      resetTool(app);
      return;
    }
    const p = snapRoofPoint(app, e, st.b ? null : st.a);
    if (!st.a) {
      st.a = p;
      return;
    }
    if (!st.b) {
      if (dist(st.a, p) >= 6) st.b = p;
      return;
    }
    const rs = roofSettings(app.store.data.settings);
    const pitch = newPlane.pitch ?? rs.roofPitch;
    const draft = draftOutline(st.a, st.b, p, newPlane.overhang ?? rs.eaveOverhang);
    if (!draft) return;
    const level = app.level();
    const a = st.a;
    const b = st.b;
    // A baseline drawn over an existing roof starts at that roof's height (Chief's rule).
    const under = (app.store.data.roofPlanes ?? []).find((x) => x.levelId === level.id && insideOrOn(a, x.outline, 0.5));
    const T = verticalThickness(rs.roofThickness, pitch);
    const baseHeight = under ? roofHeightAt(under, a) : level.elevation + level.height + T;
    const id = newId('rp');
    app.store.commit((d) => {
      d.roofPlanes = [
        ...(d.roofPlanes ?? []),
        {
          id,
          levelId: level.id,
          outline: draft.pts,
          baseA: { ...a },
          baseB: { ...b },
          up: draft.up,
          baseHeight,
          pitch,
          thickness: T,
          rafterDepth: rs.rafterDepth,
          framing: rs.roofFraming,
          auto: false,
          material: rs.roofMaterial,
        },
      ];
    });
    resetTool(app);
  },
  pointerMove(app, e) {
    st.cursor = snapRoofPoint(app, e, st.b ? null : st.a);
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && st.a) {
      resetTool(app);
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
    const draft = draftOutline(st.a, st.b, c, newPlane.overhang ?? rs.eaveOverhang);
    d.line(st.a, st.b, { color: PREVIEW, width: 2 });
    if (!draft) return;
    d.polygon(draft.pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: PREVIEW, width: 1, dash: [8, 4] } });
    const m = scale(add(st.a, st.b), 0.5);
    d.line(m, add(m, scale(draft.up, 30)), { color: ROOF_COLOR, width: 1 });
  },
  idleProps(app): PropSection[] {
    const rs = roofSettings(app.store.data.settings);
    return [
      {
        title: 'New roof planes',
        fields: [
          { kind: 'number', label: 'Pitch', value: newPlane.pitch ?? rs.roofPitch, min: 0, max: 48, step: 0.5, unit: '/12', set: (v) => (newPlane.pitch = v) },
          { kind: 'length', label: 'Eave overhang', value: newPlane.overhang ?? rs.eaveOverhang, min: 0, set: (v) => (newPlane.overhang = v) },
          {
            kind: 'button',
            label: 'Use plan defaults',
            run: () => {
              newPlane.pitch = null;
              newPlane.overhang = null;
              app.ui.refreshPanels();
            },
          },
        ],
      },
    ];
  },
});
