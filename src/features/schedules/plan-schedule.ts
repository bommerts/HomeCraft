// Schedules placed in plan view [M p.708]: a schedule table drawn on a floor
// of the plan as an object you can select, move, copy, delete and open
// (Schedule Specification), on the Schedules layer. Its text size is a
// character height in plan inches (6" prints 1/8" tall at 1/4" = 1'-0").

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { registerDrawer, registerEntityType, registerLayer, registerMigration, registerNormalizer, schedules } from '../../core/registry';
import { unitSystem } from '../../core/units';
import { composeSchedule } from '../layout/compose';
import type { El } from '../layout/elements';
import { scheduleTable } from '../layout/context';
import { scheduleSpecDialog } from '../layout/spec-dialog';
import type { ScheduleSpec } from './spec';

export interface PlanSchedule {
  id: string;
  levelId: string;
  /** Top-left corner in plan inches. */
  at: Vec2;
  scheduleId: string;
  sumSimilar: boolean;
  spec?: ScheduleSpec;
  /** Character height in plan inches. */
  size: number;
  /** Width of the table in plan inches (absent = its natural width). */
  width?: number;
}

declare module '../../core/model' {
  interface PlanData {
    /** Schedules placed in plan view (features/schedules). */
    planSchedules?: PlanSchedule[];
  }
}

export const PLAN_SCHEDULE_LAYER = 'schedules';
const TYPE = 'plan-schedule';
/** Composition font size (pt); the table is scaled so its type has the object's character height. */
const COMPOSE_PT = 8;
const CAP = 0.718;

registerLayer({ id: PLAN_SCHEDULE_LAYER, name: 'Schedules', group: 'Annotation', order: 89 });

registerMigration((d) => {
  if (!Array.isArray(d.planSchedules)) {
    delete d.planSchedules;
    return;
  }
  d.planSchedules = d.planSchedules.filter((s) => s && typeof s.id === 'string' && typeof s.scheduleId === 'string' && s.at && Number.isFinite(s.at.x) && Number.isFinite(s.at.y));
  for (const s of d.planSchedules) if (!(s.size > 0)) s.size = 6;
});
registerNormalizer((d) => {
  if (!d.planSchedules) return;
  const levels = new Set(d.levels.map((l) => l.id));
  d.planSchedules = d.planSchedules.filter((s) => levels.has(s.levelId));
  if (!d.planSchedules.length) delete d.planSchedules;
});

function findPS(app: App, id: string): PlanSchedule | undefined {
  return app.store.data.planSchedules?.find((s) => s.id === id);
}

/** Plan inches per composed paper inch for a schedule's character height. */
function factor(s: PlanSchedule): number {
  return s.size / ((COMPOSE_PT / 72) * CAP);
}

interface ComposedResult {
  els: El[];
  k: number;
  w: number;
  h: number;
}

const composedCache = {
  store: null as App['store'] | null,
  rev: -1,
  entries: new Map<string, ComposedResult>(),
};

/** The table's elements (composed in paper inches) and the scale to plan inches. */
function composed(app: App, s: PlanSchedule): ComposedResult {
  if (composedCache.store !== app.store || composedCache.rev !== app.store.revision) {
    composedCache.store = app.store;
    composedCache.rev = app.store.revision;
    composedCache.entries.clear();
  }
  const key = `${s.id}|${s.scheduleId}|${s.sumSimilar}|${unitSystem()}|${s.size}|${s.width ?? ''}|${s.spec ? JSON.stringify(s.spec) : ''}`;
  const hit = composedCache.entries.get(key);
  if (hit) return hit;
  const k = factor(s);
  const table = scheduleTable(app, s.scheduleId, s.sumSimilar, s.spec);
  const w = s.width ? s.width / k : Math.max(1.5, composeSchedule(table, { w: 1, fontSize: COMPOSE_PT, showTitle: true }).naturalWidth);
  const r = composeSchedule(table, { w, fontSize: COMPOSE_PT, showTitle: true });
  const res = { els: r.elements, k, w: r.width, h: r.height };
  if (composedCache.entries.size >= 64) composedCache.entries.clear();
  composedCache.entries.set(key, res);
  return res;
}

const hex = (c: { r: number; g: number; b: number; a: number }): string => (c.a < 1 ? `rgba(${c.r},${c.g},${c.b},${c.a})` : `#${[c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`);

/** Emit composed table elements as plan primitives at origin, scaled by k. */
export function tableToPrims(d: DrawingBuilder, els: El[], at: Vec2, k: number, dx = 0, dy = 0): void {
  const P = (x: number, y: number): Vec2 => ({ x: at.x + (x + dx) * k, y: at.y + (y + dy) * k });
  for (const el of els) {
    if (el.t === 'group') {
      tableToPrims(d, el.children, at, k, dx + (el.dx ?? 0), dy + (el.dy ?? 0));
    } else if (el.t === 'path') {
      let pts: Vec2[] = [];
      const flush = (closed: boolean): void => {
        if (pts.length >= 2) {
          if (closed || el.fill) d.polygon(pts, { ...(el.fill ? { fill: hex(el.fill) } : {}), ...(el.stroke ? { stroke: { color: hex(el.stroke.color), width: (el.stroke.width * 25.4) / 0.25 } } : {}) });
          else if (el.stroke) d.poly(pts, { stroke: { color: hex(el.stroke.color), width: (el.stroke.width * 25.4) / 0.25 } });
        }
        pts = [];
      };
      for (const s of el.segs) {
        if (s.k === 'M') {
          flush(false);
          pts.push(P(s.x, s.y));
        } else if (s.k === 'L') pts.push(P(s.x, s.y));
        else if (s.k === 'Z') flush(true);
      }
      flush(false);
    } else if (el.t === 'text') {
      const size = el.size * k;
      d.text({ x: at.x + (el.x + dx) * k, y: at.y + (el.y + dy) * k - (CAP / 2) * size }, el.text, {
        size,
        align: el.align,
        baseline: 'middle',
        color: hex(el.color),
        ...(el.bold ? { bold: true } : {}),
        ...(el.italic ? { italic: true } : {}),
      });
    }
  }
}

registerDrawer({
  id: 'plan-schedules',
  order: 86,
  draw(app, d, level) {
    for (const s of app.store.data.planSchedules ?? []) {
      if (s.levelId !== level.id) continue;
      try {
        const c = composed(app, s);
        d.with({ layer: PLAN_SCHEDULE_LAYER, ref: { type: TYPE, id: s.id }, pick: 6 }, () => {
          // A white backing so the whole table is clickable and readable over the plan.
          d.rect(s.at.x, s.at.y, c.w * c.k, c.h * c.k, { fill: '#ffffff' });
          tableToPrims(d, c.els, s.at, c.k);
        });
      } catch (err) {
        console.error('Plan schedule failed', err);
      }
    }
  },
});

registerEntityType({
  id: TYPE,
  title: (app, id) => {
    const s = findPS(app, id);
    return s ? schedules.get(s.scheduleId)?.title ?? 'Schedule' : 'Schedule';
  },
  exists: (app, id) => !!findPS(app, id),
  levelOf: (app, id) => findPS(app, id)?.levelId,
  remove(d, id) {
    d.planSchedules = (d.planSchedules ?? []).filter((s) => s.id !== id);
  },
  translate(d, id, delta) {
    const s = d.planSchedules?.find((x) => x.id === id);
    if (s) s.at = { x: s.at.x + delta.x, y: s.at.y + delta.y };
  },
  copy(app, id) {
    const s = findPS(app, id);
    return s ? JSON.parse(JSON.stringify(s)) : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as PlanSchedule;
    if (!src?.scheduleId) return null;
    const id = `ps${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
    (d.planSchedules ??= []).push({ ...JSON.parse(JSON.stringify(src)), id, levelId, at: { x: src.at.x + delta.x, y: src.at.y + delta.y } });
    return id;
  },
  bounds(app, id) {
    const s = findPS(app, id);
    if (!s) return null;
    const c = composed(app, s);
    return { minX: s.at.x, minY: s.at.y, maxX: s.at.x + c.w * c.k, maxY: s.at.y + c.h * c.k };
  },
  layerOf: () => PLAN_SCHEDULE_LAYER,
  open(app, id) {
    void scheduleSpecDialog(app, null, undefined, { planScheduleId: id });
  },
});

/** Place a schedule in plan view on the current floor, to the right of the building, and select it. */
export function placeInPlan(app: App, scheduleId: string, sumSimilar: boolean, spec?: ScheduleSpec): string {
  const levelId = app.levelId;
  const walls = app.store.wallsOn(levelId).length ? app.store.wallsOn(levelId) : app.store.data.walls;
  let x = 0;
  let y = 0;
  if (walls.length) {
    x = Math.max(...walls.flatMap((w) => [w.a.x, w.b.x])) + 48;
    y = Math.min(...walls.flatMap((w) => [w.a.y, w.b.y]));
  }
  const id = `ps${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
  app.store.commit((d) => {
    (d.planSchedules ??= []).push({ id, levelId, at: { x, y }, scheduleId, sumSimilar, size: 6, ...(spec ? { spec: JSON.parse(JSON.stringify(spec)) } : {}) });
  });
  app.select({ type: TYPE, id });
  return id;
}
