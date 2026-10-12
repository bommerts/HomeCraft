// Building framing (Chief's Build Framing / Build All Framing / Build Framing
// for Selected Object / Retain Framing): copying the automatic framing of
// assemblies into stored, individually editable members, and dropping it
// again when an assembly goes back to rebuilding automatically.

import type { App } from '../../core/app';
import { newId, type PlanData } from '../../core/model';
import { assemblyOf, type Member } from './members';
import { derivedFraming } from './model';
import { isRetained, storedOf, storeMember } from './objects';
import type { Assembly } from './settings';

/** Owners ("wall:w1", "floor:L2"...) that have automatic framing of an assembly right now. */
export function ownersOf(members: Member[], assembly: Assembly, filter?: (owner: string) => boolean): Set<string> {
  const out = new Set<string>();
  for (const m of members) if (m.owner && assemblyOf(m.owner) === assembly && (!filter || filter(m.owner))) out.add(m.owner);
  return out;
}

/** Replace the stored framing of `owners` with their automatic framing (inside a commit). Returns the member count. */
export function storeOwners(d: PlanData, derived: Member[], owners: Set<string>): number {
  if (!owners.size) return 0;
  const keep = storedOf(d).filter((m) => !m.owner || !owners.has(m.owner));
  const fresh = derived.filter((m) => m.owner && owners.has(m.owner)).map((m) => storeMember(m, newId('fm')));
  d.framingMembers = [...keep, ...fresh];
  return fresh.length;
}

/** Drop the stored framing of `owners` (inside a commit). */
export function dropOwners(d: PlanData, owners: (owner: string) => boolean): void {
  if (!d.framingMembers?.length) return;
  const keep = d.framingMembers.filter((m) => !m.owner || !owners(m.owner));
  if (keep.length !== d.framingMembers.length) d.framingMembers = keep;
}

/**
 * Build an assembly's framing once: store its automatic framing (except
 * retained owners), optionally only for the owners `filter` accepts.
 * Must run inside a store commit; `derived` is the framing from before it.
 */
export function buildOnce(d: PlanData, derived: Member[], assembly: Assembly, filter?: (owner: string) => boolean): number {
  const owners = ownersOf(derived, assembly, (o) => !isRetained(d, o) && (!filter || filter(o)));
  // Owners that no longer produce any framing lose their old stored copy too.
  dropOwners(d, (o) => assemblyOf(o) === assembly && !isRetained(d, o) && (!filter || filter(o)) && !owners.has(o));
  return storeOwners(d, derived, owners);
}

/** Retain (or stop retaining) an owner's framing: retaining stores its current framing. */
export function setRetained(app: App, owner: string, on: boolean): void {
  const derived = derivedFraming(app).members;
  app.store.commit((d) => {
    if (owner.startsWith('wall:')) {
      const w = d.walls.find((x) => x.id === owner.slice(5));
      if (!w) return;
      if (on) w.retainFraming = true;
      else delete w.retainFraming;
    } else {
      const list = (d.framingRetained ?? []).filter((o) => o !== owner);
      if (on) list.push(owner);
      if (list.length) d.framingRetained = list;
      else delete d.framingRetained;
    }
    const auto = d.settings.framingAuto?.[assemblyOf(owner) ?? 'wall'] !== false;
    if (on && !storedOf(d).some((m) => m.owner === owner)) storeOwners(d, derived, new Set([owner]));
    // Back to rebuilding automatically: its stored copy is no longer used.
    if (!on && auto) dropOwners(d, (o) => o === owner);
  });
}
