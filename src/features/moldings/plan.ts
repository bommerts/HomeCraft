// Moldings of the rooms in a plan: what each room gets, at which height,
// and where it runs. Shared by the 3D builder, the room panel, the molding
// report and the estimator. No DOM.

import type { PlanStore, Room } from '../../core/model';
import { roomKind } from '../../core/registry';
import { profileById, sizedExtent, sizedOutline, type MoldingProfile } from './profiles';
import { roomRuns, runsLength, type MoldingRun } from './runs';
import { effectiveMoldings, moldingDefaults, type MoldingSlot, type MoldingSpec } from './settings';

/** Finished ceiling height of a room above its floor: the ceilings feature's per-room height if set, else its lowest wall. */
export function roomCeiling(store: PlanStore, room: Room): number {
  const c = (room.tag as { ceiling?: { height?: unknown } } | undefined)?.ceiling?.height;
  if (typeof c === 'number' && Number.isFinite(c) && c > 12) return c;
  const hs = room.wallIds.map((id) => store.wall(id)?.height).filter((h): h is number => typeof h === 'number');
  return hs.length ? Math.min(...hs) : store.level(room.levelId)?.height ?? 96;
}

export interface PlacedMolding {
  slot: MoldingSlot;
  spec: MoldingSpec;
  profile: MoldingProfile;
  /** Height of the profile's reference above the room's floor (floor for base, rail bottom, ceiling for crown). */
  y: number;
  /** Heights the molding occupies above the floor. */
  y0: number;
  y1: number;
  runs: MoldingRun[];
  /** Length along the wall faces, inches. */
  length: number;
}

/** Every molding of a room with its runs. */
export function roomMoldings(store: PlanStore, room: Room): PlacedMolding[] {
  const eff = effectiveMoldings(room.tag, roomKind(room), moldingDefaults(store.data.settings));
  const out: PlacedMolding[] = [];
  const ceiling = roomCeiling(store, room);
  for (const slot of ['base', 'chairRail', 'crown'] as MoldingSlot[]) {
    const spec = eff[slot];
    if (!spec) continue;
    const profile = profileById(spec.profile);
    if (!profile) continue;
    const size = slot === 'chairRail' ? profile.size : spec.height;
    const ext = sizedExtent(profile, size);
    const y = slot === 'base' ? 0 : slot === 'chairRail' ? spec.height : ceiling;
    const y0 = y + ext.y0;
    const y1 = y + ext.y1;
    // A chair rail above the ceiling (or crown below the floor) is meaningless.
    if (y0 < -0.01 || y1 > ceiling + 0.01) continue;
    const runs = roomRuns(store, room, y0, y1);
    if (!runs.length) continue;
    out.push({ slot, spec, profile, y, y0, y1, runs, length: runsLength(runs) });
  }
  return out;
}

/** The outline a placed molding sweeps. */
export function placedOutline(m: PlacedMolding): ReturnType<typeof sizedOutline> {
  return sizedOutline(m.profile, m.slot === 'chairRail' ? m.profile.size : m.spec.height);
}

export interface MoldingTotal {
  slot: MoldingSlot;
  profile: MoldingProfile;
  /** Size (base/crown height) the total is for. */
  size: number;
  /** Inches along the walls. */
  length: number;
  rooms: number;
}

/** Lengths by molding and profile over the given rooms (default: every room on every floor). */
export function moldingTotals(store: PlanStore, rooms: Room[] = store.allRooms()): MoldingTotal[] {
  const map = new Map<string, MoldingTotal>();
  for (const room of rooms) {
    for (const m of roomMoldings(store, room)) {
      const size = m.slot === 'chairRail' ? m.profile.size : Math.round(m.spec.height * 8) / 8;
      const key = `${m.slot}|${m.profile.id}|${size}`;
      let t = map.get(key);
      if (!t) map.set(key, (t = { slot: m.slot, profile: m.profile, size, length: 0, rooms: 0 }));
      t.length += m.length;
      t.rooms += 1;
    }
  }
  const order: Record<MoldingSlot, number> = { base: 0, chairRail: 1, crown: 2 };
  return [...map.values()].sort((a, b) => order[a.slot] - order[b.slot] || a.profile.label.localeCompare(b.profile.label) || a.size - b.size);
}

/** Waste allowance and stock length for estimates. */
export const WASTE = 0.1;
export const STICK_FEET = 16;

/** Linear feet to order (with waste) and the number of 16' sticks. */
export function orderQuantity(lengthInches: number): { lf: number; sticks: number } {
  const lf = Math.ceil((lengthInches / 12) * (1 + WASTE) - 1e-6);
  return { lf, sticks: Math.ceil(lf / STICK_FEET) };
}
