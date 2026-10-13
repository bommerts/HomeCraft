// Mulled units, Chief Architect style [M p.609-611]: doors and windows in
// one wall within 24" of each other, with no T-junction (another wall ending
// on it) between them, are joined by Make Mulled Unit into a
// single unit with shared mullions: one rough opening, one label, one
// schedule row (a unit holding a door is treated as a door), moved and
// copied as one. Explode Mulled Unit splits it again. The unit is an opening
// whose `mulled.components` keep each door or window's own style, size and
// options, laid out left to right with a 2" mullion between them.

import type { App } from '../../core/app';
import { registerEditTool } from '../../core/edit-tools';
import { clampOpening, newId, pointOnWall, type Opening, type PlanData, type Wall } from '../../core/model';
import type { EntityRef, OpeningFrame } from '../../core/registry';
import { openingSpan, wallTees } from '../openings/tees';
import type { MullComponent } from './types';

/** Mullion width between the components of a unit. */
export const MULLION = 2;
/** Chief: doors and windows within 24" of each other can be mulled. */
export const MULL_REACH = 24;

/** The components of a unit as openings in its wall (ids "<unit>:c<k>"), with mullion flags. */
export function mullComponents(o: Opening): Opening[] {
  const comps = [...(o.mulled?.components ?? [])].sort((a, b) => a.x - b.x);
  const left = o.offset - o.width / 2;
  const top = (c: MullComponent): number => c.sill + c.height;
  return comps.map((c, k) => {
    const { x, ...rest } = c;
    const sub = { ...rest, id: `${o.id}:c${k}`, wallId: o.wallId, offset: left + x + c.width / 2 } as Opening;
    const prev = comps[k - 1];
    const next = comps[k + 1];
    // A shared mullion where the neighbour's top lines up (side-by-side units).
    if (prev && Math.abs(top(prev) - top(c)) < 0.5) sub.mullL = true;
    if (next && Math.abs(top(next) - top(c)) < 0.5) sub.mullR = true;
    return sub;
  });
}

/** The frame of a unit's component in the unit's wall. */
export function componentFrame(f: OpeningFrame, sub: Opening): OpeningFrame {
  const s0 = sub.offset - sub.width / 2;
  const s1 = sub.offset + sub.width / 2;
  return { ...f, s0, s1, c0: pointOnWall(f.wall, s0), c1: pointOnWall(f.wall, s1) };
}

/** Lay the components out left to right with mullions and fit the unit around them, keeping its centre. */
export function relayout(o: Opening): void {
  const comps = o.mulled?.components;
  if (!comps?.length) return;
  comps.sort((a, b) => a.x - b.x);
  let x = 0;
  for (const c of comps) {
    c.x = x;
    x += c.width + MULLION;
  }
  const total = x - MULLION;
  const bottom = Math.min(...comps.map((c) => c.sill));
  const top = Math.max(...comps.map((c) => c.sill + c.height));
  o.width = total;
  o.sill = bottom;
  o.height = top - bottom;
  o.kind = comps.some((c) => c.kind === 'door') ? 'door' : 'window';
}

/**
 * The units on a wall turned around (registerWallReverseHook; core turned
 * the units themselves): each component keeps its place, so they are laid
 * out from the unit's other edge, in the other order (their painted parts go
 * with them), hinged and swinging as before.
 */
export function turnMulled(d: PlanData, w: Wall): void {
  for (const o of d.openings) {
    const comps = o.wallId === w.id ? o.mulled?.components : undefined;
    if (!comps?.length) continue;
    for (const c of comps) {
      c.x = o.width - c.x - c.width;
      if (c.hingeAtB) delete c.hingeAtB;
      else c.hingeAtB = true;
      if (c.swingRight) delete c.swingRight;
      else c.swingRight = true;
    }
    // Painted parts are keyed by a component's place from the unit's left: the k-th of n is now the (n-1-k)-th.
    const moved: [string, string][] = [];
    for (const [key, m] of Object.entries(d.materials)) {
      if (!isComponentKey(o.id, key)) continue;
      const rest = key.slice(o.id.length + 2);
      const i = rest.indexOf(':');
      moved.push([`${o.id}:c${comps.length - 1 - Number(rest.slice(0, i))}${rest.slice(i)}`, m]);
      delete d.materials[key];
    }
    for (const [key, m] of moved) d.materials[key] = m;
  }
}

const COPY_SKIP = new Set(['id', 'wallId', 'offset', 'mulled', 'mullL', 'mullR']);

/** A material key of one of a unit's components ("<unit>:c<k>:<slot>"). */
function isComponentKey(unitId: string, key: string): boolean {
  return key.startsWith(`${unitId}:c`) && /^c\d+:/.test(key.slice(unitId.length + 1));
}

/**
 * Openings that can be mulled together: two or more in one wall, side by side
 * within 24", none already a unit; with the plan's `walls`, also no T-junction
 * between them (as no joint between the pieces of a wall split there).
 */
export function canMull(list: Opening[], walls?: readonly Wall[]): boolean {
  if (list.length < 2) return false;
  if (list.some((o) => o.mulled || o.kind === 'opening' || o.wallId !== list[0].wallId)) return false;
  const s = [...list].sort((a, b) => a.offset - b.offset);
  for (let i = 1; i < s.length; i++) {
    const gap = s[i].offset - s[i].width / 2 - (s[i - 1].offset + s[i - 1].width / 2);
    if (gap > MULL_REACH + 1e-6) return false;
  }
  const w = walls?.find((x) => x.id === list[0].wallId);
  if (w && wallTees(walls!, w).some((t) => t > s[0].offset && t < s[s.length - 1].offset)) return false;
  return true;
}

/** Make Mulled Unit (inside a commit). Returns the unit's id. */
export function makeMulled(d: PlanData, ids: string[]): string | null {
  const list = ids.map((id) => d.openings.find((o) => o.id === id)).filter((o): o is Opening => !!o);
  if (!canMull(list, d.walls)) return null;
  const s = [...list].sort((a, b) => a.offset - b.offset);
  const center = (s[0].offset - s[0].width / 2 + s[s.length - 1].offset + s[s.length - 1].width / 2) / 2;
  const unit: Opening = { id: s[0].id, wallId: s[0].wallId, kind: 'window', style: s[0].style, offset: center, width: 0, height: 0, sill: 0, mulled: { components: [] } };
  s.forEach((o, k) => {
    const c: Record<string, unknown> = { x: o.offset };
    for (const [key, v] of Object.entries(o)) if (!COPY_SKIP.has(key)) c[key] = v;
    if (!c.style) c.style = o.kind === 'door' ? 'hinged' : o.kind === 'window' ? 'double-hung' : 'cased-opening';
    unit.mulled!.components.push(c as MullComponent);
    // Painted parts follow the component.
    for (const [key, m] of Object.entries(d.materials)) {
      if (!key.startsWith(`${o.id}:`)) continue;
      d.materials[`${unit.id}:c${k}:${key.slice(o.id.length + 1)}`] = m;
      if (o.id !== unit.id) delete d.materials[key];
    }
    if (o.id === unit.id) for (const key of Object.keys(d.materials)) if (key.startsWith(`${o.id}:`) && !isComponentKey(unit.id, key)) delete d.materials[key];
  });
  relayout(unit);
  d.openings = d.openings.filter((o) => !ids.includes(o.id));
  const w = d.walls.find((x) => x.id === unit.wallId);
  if (w) clampOpening(w, unit, openingSpan(d.walls, w, unit.offset));
  d.openings.push(unit);
  return unit.id;
}

/** Explode Mulled Unit (inside a commit). Returns the new openings' ids. */
export function explodeMulled(d: PlanData, id: string): string[] {
  const unit = d.openings.find((o) => o.id === id);
  if (!unit?.mulled) return [];
  const subs = mullComponents(unit);
  const out: Opening[] = subs.map((sub, k) => {
    const o = { ...sub, id: k === 0 ? unit.id : newId('o') } as Opening;
    delete o.mullL;
    delete o.mullR;
    for (const [key, m] of Object.entries(d.materials)) {
      const prefix = `${unit.id}:c${k}:`;
      if (key.startsWith(prefix)) {
        d.materials[`${o.id}:${key.slice(prefix.length)}`] = m;
        delete d.materials[key];
      }
    }
    return o;
  });
  // Component paint left over (components dropped) goes with the unit.
  for (const key of Object.keys(d.materials)) if (isComponentKey(unit.id, key)) delete d.materials[key];
  d.openings = d.openings.filter((o) => o.id !== id).concat(out);
  return out.map((o) => o.id);
}

// ---------------------------------------------------------------------------
// Edit tools

const openingsOf = (app: App, refs: EntityRef[]): Opening[] =>
  refs
    .filter((r) => r.type === 'opening')
    .map((r) => app.store.data.openings.find((o) => o.id === r.id))
    .filter((o): o is Opening => !!o);

registerEditTool({
  id: 'dwl.makeMulled',
  label: 'Make Mulled Unit',
  order: 226,
  types: ['opening'],
  description: 'Make Mulled Unit: join the selected doors and windows (in one wall, within 24" of each other) into one unit with shared mullions.',
  appliesTo: (app, refs) => refs.length >= 2 && openingsOf(app, refs).length === refs.length,
  enabled: (app, refs) => canMull(openingsOf(app, refs), app.store.data.walls),
  run: (app, refs) => {
    let id: string | null = null;
    app.store.commit((d) => (id = makeMulled(d, refs.map((r) => r.id))));
    if (id) app.select({ type: 'opening', id });
    else app.ui.toast('Mulled units join doors and windows in one wall within 24" of each other.', 'error');
  },
});

registerEditTool({
  id: 'dwl.explodeMulled',
  label: 'Explode Mulled Unit',
  order: 227,
  types: ['opening'],
  multi: false,
  description: 'Explode Mulled Unit: split the selected mulled unit into its doors and windows.',
  appliesTo: (app, refs) => openingsOf(app, refs).some((o) => !!o.mulled),
  run: (app, refs) => {
    const unit = openingsOf(app, refs).find((o) => o.mulled);
    if (!unit) return;
    let ids: string[] = [];
    app.store.commit((d) => (ids = explodeMulled(d, unit.id)));
    app.select(ids.map((id) => ({ type: 'opening', id })) as never);
  },
});
