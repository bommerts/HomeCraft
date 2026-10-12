// Ceilings: per-room ceiling types (flat, vaulted, cathedral, tray,
// coffered, none) and heights, stored on the room's tag (RoomTag.ceiling).
//
// - Room properties get a "Ceiling" section; Build > Ceilings applies a type
//   to the selected rooms.
// - The core 'ceilings' 3D builder is replaced (in init, so it wins whatever
//   the folder load order) by one that builds each type, cut by stairwells.
// - A cathedral ceiling is the underside of the roof over the room (Chief:
//   Flat Ceiling Over This Room unchecked); vaults and own-pitch cathedrals
//   are held under the roof planes and the floor structure above.
// - Walls under vaulted/cathedral ceilings rise to meet them, never above
//   the roof's underside (a wall top-profile hook); changing a room's
//   ceiling height moves its walls.
// - The plan shows tray/coffer outlines, vault arrows, ridge lines and a
//   ceiling note under the room label (layer 'ceiling-lines').
// - The estimator lists ceiling drywall by type, tray crown and coffer beams.
// - Room Specification > Structure (props.ts): absolute and relative heights,
//   Roof / Flat Ceiling Over This Room, finishes, a section diagram, and the
//   room's floor height (room-floor.ts: sunken and step-up rooms).

import { registerBuilder3D, registerFeature, registerMigration, registerNormalizer } from '../../core/registry';
import { wallHooks } from '../walls/index';
import { buildCeilings } from './build';
import { installRoomFloors } from './room-floor';
import { sanitizePlanCeilings } from './spec';
import { topProfileHook } from './walls';
import './ceilings.css';
import './draw';
import './planes';
import './props';
import './estimate';

export type { CeilingSpec, CeilingType } from './spec';
export { ceilingHeightAt, resolveCeiling } from './resolve';

registerMigration(sanitizePlanCeilings);
registerNormalizer(sanitizePlanCeilings);

// Walls under sloped ceilings rise to meet them.
if (!wallHooks.topProfile.includes(topProfileHook)) wallHooks.topProfile.push(topProfileHook);

registerFeature({
  id: 'ceilings',
  init() {
    // Replace the core flat-ceiling builder (same id) after every module has loaded.
    registerBuilder3D({ id: 'ceilings', order: 30, build: buildCeilings });
    // Sunken and step-up rooms: the floors and the objects in them follow the room's floor height.
    installRoomFloors();
  },
});
