// A room's name as its label and lists show it. No DOM.

import type { Room } from '../../core/model';
import { roomTypes } from '../../core/registry';

export function isUnspecified(room: Room): boolean {
  return !room.tag?.type || room.tag.type === 'unspecified';
}

/** The name a room's label shows ('' for an unnamed Unspecified room). */
export function labelName(room: Room): string {
  if (room.tag?.name) return room.tag.name;
  if (isUnspecified(room)) return '';
  return roomTypes.get(room.tag!.type!)?.label ?? '';
}
