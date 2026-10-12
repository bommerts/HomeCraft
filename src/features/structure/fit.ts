// Fitting library columns and soffits to the ceiling. A column runs from the
// floor to the ceiling above it (vaulted ceilings included); a soffit keeps
// its bottom and reaches up to the ceiling (Chief's Place Under Ceiling).
//
// The fit is kept: an object with props.fitCeiling is refitted by the
// normalizer whenever the plan changes (a new ceiling height, a cathedral
// ceiling, a moved column), in the same undo step. props.fitted remembers the
// size it was fitted to; when the height or bottom is then edited by hand the
// fit turns itself off, as Chief unchecks Automatic Height. Placement marks a
// new object with props.autoFit, which the normalizer turns into a kept fit.

import { getApp, type App } from '../../core/app';
import type { PlacedObject, PlanData } from '../../core/model';
import { catalog, type Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { ceilingHeightAt } from '../ceilings/resolve';
import { floorOffsetAt } from '../ceilings/room-floor';

export type FitKind = 'column' | 'soffit';

export function fitKindOf(o: PlacedObject): FitKind | null {
  const cat = catalog.get(o.catalogId)?.category ?? '';
  if (cat.startsWith('Structure/Columns')) return 'column';
  if (cat.startsWith('Structure/Soffits')) return 'soffit';
  return null;
}

/** Ceiling height above the level's floor at the object's centre. */
function ceilingOver(app: App | null, d: PlanData, o: PlacedObject, fresh: boolean): number {
  const level = d.levels.find((l) => l.id === o.levelId);
  const fallback = level?.height ?? d.settings.ceilingHeight;
  if (!app || app.store.data !== d) return fallback;
  try {
    return ceilingHeightAt(app, o.levelId, { x: o.x, y: o.y }, fresh);
  } catch {
    return fallback;
  }
}

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Smallest soffit height a fit leaves (a soffit whose bottom is at the ceiling hangs from it instead). */
const MIN_SOFFIT = 1;

/**
 * The size that fits a ceiling `ceiling` above the object's floor: columns
 * floor to ceiling; soffits keep their bottom and stretch up to the ceiling
 * (when the bottom is at or above the ceiling, they keep their height and
 * hang from it).
 */
export function fitSize(ceiling: number, o: Pick<PlacedObject, 'height' | 'elevation'>, kind: FitKind): { height: number; elevation: number } {
  if (kind === 'column') return { elevation: 0, height: r2(Math.max(12, ceiling)) };
  const bottom = Math.max(0, o.elevation);
  if (ceiling - bottom >= MIN_SOFFIT) return { elevation: r2(bottom), height: r2(ceiling - bottom) };
  return { elevation: r2(Math.max(0, ceiling - o.height)), height: o.height };
}

/** Fit an object (inside a commit), from its own floor in a sunken or step-up room. */
export function fitObject(app: App | null, d: PlanData, o: PlacedObject, kind: FitKind, fresh = false): void {
  const floor = app && app.store.data === d ? floorOffsetAt(app.store, o.levelId, { x: o.x, y: o.y }) : 0;
  const s = fitSize(ceilingOver(app, d, o, fresh) - floor, o, kind);
  o.height = s.height;
  o.elevation = s.elevation;
}

const TOL = 0.01;

/** The object was resized or moved up or down by hand since it was last fitted. */
function editedByHand(o: PlacedObject): boolean {
  const f = o.props?.fitted;
  if (!Array.isArray(f) || f.length !== 2) return false;
  return Math.abs(o.height - Number(f[0])) > TOL || Math.abs(o.elevation - Number(f[1])) > TOL;
}

function dropFit(o: PlacedObject): void {
  if (!o.props) return;
  delete o.props.autoFit;
  delete o.props.fitCeiling;
  delete o.props.fitted;
  if (!Object.keys(o.props).length) delete o.props;
}

/** Normalizer: fit objects that were just placed or asked to fit, and keep fitted objects fitted. */
export function autoFitNormalizer(d: PlanData): void {
  let app: App | null | undefined;
  for (const o of d.objects) {
    const p = o.props;
    if (!p || (!p.autoFit && !p.fitCeiling)) continue;
    const kind = fitKindOf(o);
    if (!kind || (!p.autoFit && editedByHand(o))) {
      dropFit(o);
      continue;
    }
    delete p.autoFit;
    p.fitCeiling = true;
    if (app === undefined) {
      try {
        app = getApp();
      } catch {
        app = null;
      }
    }
    fitObject(app, d, o, kind, true);
    p.fitted = [o.height, o.elevation];
  }
}

/** Item property fields: the ceiling height there and Chief's fit toggle. */
export function fitFields(kind: FitKind): (app: App, o: PlacedObject) => Field[] {
  return (app, o) => {
    const ceiling = ceilingHeightAt(app, o.levelId, { x: o.x, y: o.y }) - floorOffsetAt(app.store, o.levelId, { x: o.x, y: o.y });
    return [
      { kind: 'info', label: 'Ceiling here', value: formatLength(ceiling) },
      {
        kind: 'checkbox',
        label: kind === 'column' ? 'Floor to Ceiling' : 'Place Under Ceiling',
        value: !!o.props?.fitCeiling,
        set: (v) =>
          app.store.commit((d) => {
            const x = d.objects.find((y) => y.id === o.id);
            if (!x) return;
            if (v) x.props = { ...(x.props ?? {}), autoFit: true };
            else dropFit(x);
          }),
      },
    ];
  };
}
