// Fitting library columns and soffits to the ceiling: a new column runs from
// the floor to the ceiling above it (vaulted ceilings included) and a new
// soffit hangs from the ceiling. Placement marks the object (props.autoFit);
// the normalizer fits it in the same undo step. Properties offer a refit.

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

/** Ceiling height above the object's floor at its centre. */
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

/** Fit an object (inside a commit): columns floor to ceiling, soffits up against the ceiling (in a sunken or step-up room, from its own floor). */
export function fitObject(app: App | null, d: PlanData, o: PlacedObject, kind: FitKind, fresh = false): void {
  const floor = app && app.store.data === d ? floorOffsetAt(app.store, o.levelId, { x: o.x, y: o.y }) : 0;
  const ceiling = ceilingOver(app, d, o, fresh) - floor;
  if (kind === 'column') {
    o.elevation = 0;
    o.height = r2(Math.max(12, ceiling));
  } else {
    o.elevation = r2(Math.max(0, ceiling - o.height));
  }
}

/** Normalizer: fit objects that were just placed. */
export function autoFitNormalizer(d: PlanData): void {
  const pending = d.objects.filter((o) => o.props?.autoFit);
  if (!pending.length) return;
  let app: App | null = null;
  try {
    app = getApp();
  } catch {
    app = null;
  }
  for (const o of pending) {
    const kind = fitKindOf(o);
    if (kind) fitObject(app, d, o, kind, true);
    if (o.props) {
      delete o.props.autoFit;
      if (!Object.keys(o.props).length) delete o.props;
    }
  }
}

/** Item property fields: the ceiling height there and a refit button. */
export function fitFields(kind: FitKind): (app: App, o: PlacedObject) => Field[] {
  return (app, o) => {
    const ceiling = ceilingHeightAt(app, o.levelId, { x: o.x, y: o.y }) - floorOffsetAt(app.store, o.levelId, { x: o.x, y: o.y });
    return [
      { kind: 'info', label: 'Ceiling here', value: formatLength(ceiling) },
      {
        kind: 'button',
        label: kind === 'column' ? 'Fit floor to ceiling' : 'Move up to ceiling',
        run: () =>
          app.store.commit((d) => {
            const x = d.objects.find((y) => y.id === o.id);
            if (x) fitObject(app, d, x, kind);
          }),
      },
    ];
  };
}
