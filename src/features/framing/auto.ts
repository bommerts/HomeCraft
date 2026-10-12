// Automatic framing members as selectable objects. In Chief Architect every
// framing member can be clicked, opened and edited, even while its wall,
// platform or roof plane rebuilds automatically. Here such a member is
// regenerated from the model on every change, so selecting one gives it a
// 'framing-member' ref with an "auto:" id made from where it is (its owner,
// role and ends). Changing, moving or deleting it first retains the framing of
// its assembly (Retain Framing: it is stored member by member and no longer
// rebuilt), so the change is kept, and then works on the stored copy. The
// selection follows the member through that, and back again on undo.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { newId, type PlanData } from '../../core/model';
import { assemblyOf, type Member } from './members';
import { derivedFraming, framingModel } from './model';
import { findStored, isRetained, memberOf, storedOf, storeMember, type StoredMember } from './objects';

export const AUTO_PREFIX = 'auto:';

export const isAutoId = (id: string): boolean => id.startsWith(AUTO_PREFIX);

/** A generated member of a wall, platform or roof plane (not stored, not part of a drawn truss or blocking run). */
export function isAutoMember(m: Member): boolean {
  return !m.storedId && !!assemblyOf(m.owner);
}

const ids = new WeakMap<Member, string>();
const q = (n: number): number => Math.round(n * 8);

/** The id of an automatic member: stable while the member stays where it is. */
export function autoId(m: Member): string {
  let id = ids.get(m);
  if (!id) {
    id = `${AUTO_PREFIX}${m.owner}|${m.role}|${q(m.a.x)},${q(m.a.y)},${q(m.a.z)}|${q(m.b.x)},${q(m.b.y)},${q(m.b.z)}`;
    ids.set(m, id);
  }
  return id;
}

export const autoRef = (m: Member): EntityRef => ({ type: 'framing-member', id: autoId(m) });

const indexes = new WeakMap<object, Map<string, Member>>();

/** The automatic member with this id while its assembly still rebuilds automatically. */
export function liveAuto(app: App, id: string): Member | undefined {
  bound = app;
  const model = framingModel(app);
  let index = indexes.get(model);
  if (!index) {
    index = new Map();
    for (const m of model.members) if (isAutoMember(m)) index.set(autoId(m), m);
    indexes.set(model, index);
  }
  return index.get(id);
}

/** Stored copies made from automatic members: auto id -> stored member id (this session). */
const copies = new Map<string, string>();

/** The stored copy of an automatic member, once an edit retained its assembly. */
export function storedFor(d: PlanData, id: string): StoredMember | undefined {
  const sid = copies.get(id);
  return sid ? findStored(d, sid) : undefined;
}

/** What an auto id stands for now: its stored copy, or the live member. */
export function resolveAuto(app: App, id: string): { stored: StoredMember; live?: undefined } | { live: Member; stored?: undefined } | null {
  bound = app;
  const stored = storedFor(app.store.data, id);
  if (stored) return { stored };
  const live = liveAuto(app, id);
  return live ? { live } : null;
}

let bound: App | null = null;

/** Remember the app (entity hooks that only get the plan data need its framing model). */
export function bindAutoFraming(app: App): void {
  bound = app;
}

const near = (a: Member, b: Member): boolean =>
  a.role === b.role && Math.abs(a.a.x - b.a.x) + Math.abs(a.a.y - b.a.y) + Math.abs(a.a.z - b.a.z) + Math.abs(a.b.x - b.b.x) + Math.abs(a.b.y - b.b.y) + Math.abs(a.b.z - b.b.z) < 0.05;

/** Mark an assembly owner's framing as retained (inside a commit). */
function retain(d: PlanData, owner: string): void {
  if (owner.startsWith('wall:')) {
    const w = d.walls.find((x) => x.id === owner.slice(5));
    if (w) w.retainFraming = true;
    return;
  }
  if (!d.framingRetained?.includes(owner)) d.framingRetained = [...(d.framingRetained ?? []), owner];
}

/**
 * Inside a commit: the stored copy of the automatic member `id`, retaining
 * its assembly's framing first when it is not stored yet. Undefined when
 * the member no longer exists.
 */
export function ensureStored(d: PlanData, id: string): StoredMember | undefined {
  const have = storedFor(d, id);
  if (have) return have;
  const app = bound;
  const m = app ? liveAuto(app, id) : undefined;
  if (!app || !m?.owner) return undefined;
  const owner = m.owner;
  let mine: StoredMember | undefined;
  if (!storedOf(d).some((x) => x.owner === owner)) {
    const fresh = derivedFraming(app)
      .members.filter((x) => x.owner === owner)
      .map((x) => {
        const sm = storeMember(x, newId('fm'));
        copies.set(autoId(x), sm.id);
        if (x === m) mine = sm;
        return sm;
      });
    d.framingMembers = [...storedOf(d), ...fresh];
  }
  mine ??= storedOf(d).find((x) => x.owner === owner && near(memberOf(x), m));
  if (!mine) return undefined;
  copies.set(id, mine.id);
  if (!isRetained(d, owner)) {
    retain(d, owner);
    announce(app, owner);
  }
  return mine;
}

const announced = new Set<string>();

/** Tell the user once that the framing they edited is now retained. */
function announce(app: App, owner: string): void {
  if (announced.has(owner)) return;
  announced.add(owner);
  setTimeout(() => {
    announced.delete(owner);
    // A drag that was cancelled restored the plan: nothing to say.
    if (!isRetained(app.store.data, owner)) return;
    app.ui.toast(`${retainedWhere(app, owner)} The change is kept when framing is rebuilt.`, 'info');
  }, 0);
}

/** Where the Retain Framing check box of an owner is, for messages. */
export function retainedWhere(app: App, owner: string): string {
  const i = owner.indexOf(':');
  const kind = owner.slice(0, i);
  const id = owner.slice(i + 1);
  const level = app.store.level(id)?.name ?? '';
  if (kind === 'wall') return 'This wall’s framing is now retained (Wall Specification > Structure > Retain Wall Framing).';
  if (kind === 'floor') return `The ${level} floor framing is now retained (Room Specification > Structure > Retain Floor Framing).`;
  if (kind === 'ceiling') return `The ${level} ceiling framing is now retained (Room Specification > Structure > Retain Ceiling Framing).`;
  return 'This roof plane’s framing is now retained (Roof Plane Specification > Structure > Retain Framing).';
}
