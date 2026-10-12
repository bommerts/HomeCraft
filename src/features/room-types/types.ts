// A plan's room types (Chief Architect's Room Types dialog [M p.444–446]):
// the built-in table (./defs.ts) and types other features register, with
// the plan's own changes on top — names, Functions, Living and Conditioned
// Area, floor and ceiling finishes, plan fill, label content and moldings —
// plus the types the user made (Copy) and the ones they deleted. The edits
// are plan data (undoable, saved); the shared roomTypes registry is kept in
// step so roomKind() and every type label follow them. No DOM.

import type { PlanData, RoomTag } from '../../core/model';
import { registerRoomType, roomTypes, type RoomKind, type RoomType } from '../../core/registry';
import type { MoldingItem } from '../moldings/settings';
import {
  conditionedByFunction,
  functionOfKind,
  isRoomFunction,
  kindOfFunction,
  livingByFunction,
  ROOM_TYPE_DEFS,
  trimClassOf,
  trimClassOfKind,
  typeDef,
  type RoomFunction,
  type TrimClass,
} from './defs';

/** Which parts of the automatic label a type shows (Room Type Defaults > Label). */
export interface TypeLabelParts {
  /** Show Room Label (the name line); false suppresses the label. */
  name?: boolean;
  dims?: boolean;
  area?: boolean;
}

/** A plan's changes to one room type, or a type the user made with Copy. */
export interface RoomTypeEdit {
  label?: string;
  fn?: RoomFunction;
  /** Include in the Living Area (absent: by Function). */
  living?: boolean;
  /** Include in the Conditioned Area (absent: by Function). */
  conditioned?: boolean;
  /** Floor / ceiling finish material; null = none (the plain default finish). */
  floor?: string | null;
  ceiling?: string | null;
  /** Plan fill colour of rooms of this type; '' = no fill. Absent = the default tint. */
  fill?: string;
  /** Label content (absent keys follow Room Labels defaults). */
  labelParts?: TypeLabelParts;
  /** The type's moldings (absent = Use Floor Default). */
  moldings?: MoldingItem[];
  /** Made by Copy: the type it was copied from (its trim class follows it). */
  from?: string;
  order?: number;
  deleted?: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    /** Room Types dialog: the plan's changes to room types and its own types, by type id. */
    roomTypeEdits?: Record<string, RoomTypeEdit>;
  }
  interface RoomTag {
    /**
     * Per-room label toggles; absent keys follow the room type's and the
     * plan's Room Labels defaults. `show: false` = Suppress Label.
     */
    labelOptions?: { show?: boolean; name?: boolean; dims?: boolean; area?: boolean };
    /** Include this room in the Living Area total (absent = by room type). */
    livingArea?: boolean;
    /** Include in the Conditioned Area (absent = by room type). */
    conditioned?: boolean;
    /**
     * The room type whose defaults were last applied, with the finishes it
     * set. A finish the user painted afterwards (different from the one
     * recorded here) is kept when the type changes.
     */
    typeApplied?: { type: string; floor?: string; ceiling?: string };
  }
}

/** A room type as the plan sees it. */
export interface PlanRoomType {
  id: string;
  label: string;
  order: number;
  fn: RoomFunction;
  kind: RoomKind;
  floor?: string;
  ceiling?: string;
  /** Plan fill colour; '' = none; undefined = the default tint. */
  fill?: string;
  living: boolean;
  conditioned: boolean;
  labelParts: TypeLabelParts;
  moldings?: MoldingItem[];
  trim: TrimClass;
  chairRail: boolean;
  /** One of our built-in types. */
  builtin: boolean;
  /** Registered by another feature (its own apply also runs). */
  foreign: boolean;
  /** Made in this plan (Copy). */
  custom: boolean;
  /** The plan changed it from its built-in or registered defaults. */
  edited: boolean;
}

/** The registered types we did not register ourselves (other features'), as they registered them. */
const foreignBase = new Map<string, RoomType>();
const mine = new WeakSet<RoomType>();

function noteForeign(): void {
  for (const t of roomTypes.all()) if (!mine.has(t)) foreignBase.set(t.id, t);
}

const editsOf = (d: Pick<PlanData, 'roomTypeEdits'> | null | undefined): Record<string, RoomTypeEdit> => {
  const e = d?.roomTypeEdits;
  return e && typeof e === 'object' ? e : {};
};

function trimOf(id: string, e: RoomTypeEdit | undefined, kind: RoomKind, seen = new Set<string>()): TrimClass {
  if (kind === 'exterior') return 'none';
  if (kind === 'open-below') return 'crown-only';
  if (typeDef(id)) return trimClassOf(id, kind);
  if (e?.from && !seen.has(e.from)) {
    seen.add(id);
    return trimOf(e.from, undefined, kind, seen);
  }
  return trimClassOfKind(kind);
}

function resolve(id: string, e: RoomTypeEdit | undefined): PlanRoomType | null {
  const def = ROOM_TYPE_DEFS.find((t) => t.id === id);
  const foreign = def ? undefined : foreignBase.get(id);
  if (!def && !foreign && !e) return null;
  const src = !def && !foreign && e?.from ? ROOM_TYPE_DEFS.find((t) => t.id === e.from) : undefined;
  const baseFn: RoomFunction = def ? def.fn ?? 'interior' : foreign ? functionOfKind(foreign.kind) : src?.fn ?? 'interior';
  const fn = isRoomFunction(e?.fn) ? e!.fn! : baseFn;
  const kind = kindOfFunction(fn);
  const pick = (slot: 'floor' | 'ceiling'): string | undefined => {
    const v = e?.[slot];
    if (v === null) return undefined;
    if (typeof v === 'string') return v;
    return def?.[slot] ?? (!foreign ? src?.[slot] : undefined);
  };
  const chairOf = (x: string | undefined): boolean => !!(x && typeDef(x)?.chairRail);
  return {
    id,
    label: (typeof e?.label === 'string' && e.label.trim()) || def?.label || foreign?.label || id,
    order: typeof e?.order === 'number' ? e.order : def?.order ?? foreign?.order ?? 500,
    fn,
    kind,
    floor: pick('floor'),
    ceiling: pick('ceiling'),
    fill: typeof e?.fill === 'string' ? e.fill : undefined,
    living: typeof e?.living === 'boolean' ? e.living : livingByFunction(fn),
    conditioned: typeof e?.conditioned === 'boolean' ? e.conditioned : conditionedByFunction(fn),
    labelParts: { ...(e?.labelParts ?? {}) },
    moldings: Array.isArray(e?.moldings) ? e!.moldings : undefined,
    trim: trimOf(id, e, kind),
    chairRail: def ? !!def.chairRail : chairOf(e?.from),
    builtin: !!def,
    foreign: !!foreign,
    custom: !def && !foreign,
    edited: !!e && Object.keys(e).some((k) => k !== 'order' && k !== 'from'),
  };
}

/** Every room type of the plan (deleted ones left out), in list order. */
export function planTypes(d: Pick<PlanData, 'roomTypeEdits'> | null | undefined, opts: { deleted?: boolean } = {}): PlanRoomType[] {
  noteForeign();
  const edits = editsOf(d);
  const ids = new Set<string>([...ROOM_TYPE_DEFS.map((t) => t.id), ...foreignBase.keys(), ...Object.keys(edits)]);
  const out: PlanRoomType[] = [];
  for (const id of ids) {
    const e = edits[id];
    if (e?.deleted && !opts.deleted) continue;
    const t = resolve(id, e);
    if (t) out.push(t);
  }
  return out.sort((a, b) => a.order - b.order || a.label.localeCompare(b.label));
}

/** One room type as the plan sees it (also a deleted one, so rooms that still use it keep their label). */
export function planType(d: Pick<PlanData, 'roomTypeEdits'> | null | undefined, id: string | undefined): PlanRoomType | undefined {
  noteForeign();
  const key = id || 'unspecified';
  const edits = editsOf(d);
  return resolve(key, edits[key]) ?? undefined;
}

/** True when a type is deleted from the plan's list. */
export function isDeletedType(d: Pick<PlanData, 'roomTypeEdits'> | null | undefined, id: string): boolean {
  return !!editsOf(d)[id]?.deleted;
}

// ---------------------------------------------------------------------------
// Applying a type's defaults to a room

/** Hooks run whenever a type's defaults are applied to a tag (e.g. moldings reset to the type's). */
export const typeApplyHooks: ((d: PlanData, tag: RoomTag, typeId: string) => void)[] = [];

/**
 * Apply a room type's defaults to a tag: its floor and ceiling finishes
 * replace the previous type's (or the plain default), but a finish the user
 * painted themselves is kept. Records what was applied in `tag.typeApplied`.
 * `hooks: false` skips typeApplyHooks (used when first recording defaults
 * for a room typed before this feature existed, so nothing else is reset).
 */
export function applyTypeDefaults(d: PlanData, tagId: string, typeId: string, opts: { hooks?: boolean } = {}): void {
  const tag = d.roomTags.find((t) => t.id === tagId);
  if (!tag) return;
  const t = planType(d, typeId);
  const edit = editsOf(d)[typeId];
  const prev = tag.typeApplied;
  const next: NonNullable<RoomTag['typeApplied']> = { type: typeId };
  for (const slot of ['floor', 'ceiling'] as const) {
    const key = `${tagId}:${slot}`;
    const cur = d.materials[key];
    const userPainted = cur !== undefined && cur !== prev?.[slot];
    if (userPainted) continue;
    // Types other features register keep their own finishes unless the plan set one.
    if ((!t || t.foreign) && typeId !== 'unspecified' && edit?.[slot] === undefined) {
      if (cur !== undefined) next[slot] = cur;
      continue;
    }
    const want = t?.[slot];
    if (want) {
      d.materials[key] = want;
      next[slot] = want;
    } else delete d.materials[key];
  }
  tag.typeApplied = next;
  if (opts.hooks !== false) for (const h of typeApplyHooks) h(d, tag, typeId);
}

/**
 * Keep every tag's applied defaults in step with its type: types can be set
 * by other features or older files without going through RoomType.apply,
 * and a type's finishes can change in the Room Types dialog (rooms whose
 * finish still is the type's previous default follow it, like Chief's
 * dynamic defaults; rooms the user painted keep their finish).
 */
export function syncTypeDefaults(d: PlanData): void {
  for (const tag of d.roomTags) {
    const cur = tag.type ?? 'unspecified';
    const applied = tag.typeApplied;
    if (applied?.type === cur) {
      const t = planType(d, cur);
      if (!t || t.foreign) continue;
      for (const slot of ['floor', 'ceiling'] as const) {
        if (applied[slot] === t[slot]) continue;
        const key = `${tag.id}:${slot}`;
        if (d.materials[key] !== applied[slot]) continue;
        if (t[slot]) d.materials[key] = t[slot]!;
        else delete d.materials[key];
        tag.typeApplied = { ...tag.typeApplied!, [slot]: t[slot] };
        if (!t[slot]) delete tag.typeApplied[slot];
      }
      continue;
    }
    if (applied === undefined && cur === 'unspecified') continue;
    applyTypeDefaults(d, tag.id, cur, { hooks: applied !== undefined });
  }
}

/** Rooms whose type was deleted become Unspecified. */
export function dropDeletedTypes(d: PlanData): void {
  const edits = editsOf(d);
  for (const tag of d.roomTags) {
    if (tag.type && edits[tag.type]?.deleted) {
      tag.type = undefined;
      applyTypeDefaults(d, tag.id, 'unspecified');
    }
  }
}

// ---------------------------------------------------------------------------
// The shared registry

/**
 * Register (or re-register) every type so the shared roomTypes registry
 * matches the plan: labels, kinds and order. Registers only what changed, so
 * views rebuild only when a type really changed.
 */
export function syncRoomTypeRegistry(d: Pick<PlanData, 'roomTypeEdits'> | null | undefined): void {
  noteForeign();
  for (const t of planTypes(d, { deleted: true })) {
    const cur = roomTypes.get(t.id);
    if (cur && mine.has(cur) && cur.label === t.label && (cur.kind ?? 'interior') === t.kind && (cur.order ?? 0) === t.order) continue;
    if (cur && !mine.has(cur) && !t.edited && !t.custom) continue;
    const foreign = foreignBase.get(t.id);
    const id = t.id;
    const entry: RoomType = {
      id,
      label: t.label,
      order: t.order,
      kind: t.kind,
      apply: (dd, tagId) => {
        foreign?.apply?.(dd, tagId);
        applyTypeDefaults(dd, tagId, id);
      },
    };
    mine.add(entry);
    registerRoomType(entry);
  }
  // A type another feature registered that the plan no longer edits goes back to theirs.
  for (const [id, base] of foreignBase) {
    const cur = roomTypes.get(id);
    if (cur && cur !== base && mine.has(cur) && !planType(d, id)?.edited) registerRoomType(base);
  }
}

/** Register the built-in types (with their defaults) in the shared registry. */
export function registerBuiltinTypes(): void {
  syncRoomTypeRegistry(null);
}

/** Copy a type into a new, plan-made type; returns its id. */
export function copyType(d: PlanData, srcId: string, label: string, newIdFn: () => string): string {
  const src = planType(d, srcId);
  const id = newIdFn();
  const edits = (d.roomTypeEdits ??= {});
  const e = editsOf(d)[srcId] ?? {};
  edits[id] = {
    label,
    fn: src?.fn ?? 'interior',
    living: src?.living,
    conditioned: src?.conditioned,
    floor: src?.floor ?? null,
    ceiling: src?.ceiling ?? null,
    ...(src?.fill !== undefined ? { fill: src.fill } : {}),
    ...(e.labelParts ? { labelParts: { ...e.labelParts } } : {}),
    ...(src?.moldings ? { moldings: JSON.parse(JSON.stringify(src.moldings)) as MoldingItem[] } : {}),
    from: src?.custom ? editsOf(d)[srcId]?.from ?? srcId : srcId,
    order: (src?.order ?? 500) + 0.5,
  };
  return id;
}

/** Change a type's settings (removes keys set back to undefined; drops an empty edit). */
export function editType(d: PlanData, id: string, fn: (e: RoomTypeEdit) => void): void {
  const edits = (d.roomTypeEdits ??= {});
  const e: RoomTypeEdit = { ...(edits[id] ?? {}) };
  fn(e);
  for (const k of Object.keys(e) as (keyof RoomTypeEdit)[]) if (e[k] === undefined) delete e[k];
  if (Object.keys(e).length) edits[id] = e;
  else delete edits[id];
  if (!Object.keys(edits).length) delete d.roomTypeEdits;
}
