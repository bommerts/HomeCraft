// Room labels as objects of their own (Chief Architect X18: a room label
// has its own move handle and can be dragged, rotated or given a fixed
// position [M p.454, p.733]): the 'room-label' entity. Clicking a label
// selects it (not the cabinet or bed under it); dragging it, its Move
// handle or the arrow keys moves it relative to the room's centre (or to
// its fixed position); double-click opens the room's specification; Delete
// suppresses the label.

import { getApp, type App } from '../../core/app';
import { labelPoint, type Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type Room } from '../../core/model';
import { registerEntityType, type DragSession, type Handle } from '../../core/registry';
import { labelAnchor, movedLabelSpec } from './labels';
import { labelName } from './naming';
import { tagRoomForEditing } from './ui';

/** Where a room's label is centred. */
export function roomLabelAnchor(room: Room): Vec2 {
  return labelAnchor(labelPoint(room.inner), room.tag?.labelSpec);
}

/** The tag of a room in `d` by the room's centre (for a room found by id in the store). */
function tagIn(d: PlanData, id: string) {
  return d.roomTags.find((t) => t.id === id);
}

/**
 * Drag a room's label: the room gets a tag on the first move if it has none,
 * and the selection follows it to the tag id.
 */
function labelDrag(app: App, roomId: string, start: Vec2): DragSession | null {
  const room = app.store.room(roomId);
  if (!room) return null;
  const center = labelPoint(room.inner);
  const spec0 = room.tag?.labelSpec ? { ...room.tag.labelSpec } : undefined;
  let tagId: string | null = room.tag?.id ?? null;
  return {
    move(p) {
      const d = app.store.data;
      let tag = tagId ? tagIn(d, tagId) : undefined;
      if (!tag) {
        tag = ensureRoomTag(d, room);
        tagId = tag.id;
      }
      const delta = { x: Math.round((p.x - start.x) * 4) / 4, y: Math.round((p.y - start.y) * 4) / 4 };
      tag.labelSpec = movedLabelSpec(spec0, center, delta);
    },
    end() {
      if (tagId && tagId !== roomId) {
        const id = tagId;
        setTimeout(() => app.select({ type: 'room-label', id }), 0);
      }
    },
  };
}

registerEntityType({
  id: 'room-label',
  title: (app, id) => {
    const r = app.store.room(id);
    const name = r ? labelName(r) : '';
    return name ? `Room Label (${name})` : 'Room Label';
  },
  exists: (app, id) => {
    const r = app.store.room(id);
    return !!r && r.tag?.labelOptions?.show !== false;
  },
  levelOf: (app, id) => app.store.room(id)?.levelId,
  // Chief: deleting a room label turns Show Room Label off (Suppress Label).
  // Only when labels alone are deleted: a marquee of furniture that happens
  // to take in a label must not hide it.
  remove(d, id) {
    let onlyLabels = true;
    try {
      onlyLabels = getApp().selection.every((r) => r.type === 'room-label');
    } catch {
      onlyLabels = true;
    }
    const tag = tagIn(d, id);
    if (tag && onlyLabels) tag.labelOptions = { ...(tag.labelOptions ?? {}), show: false };
  },
  translate(d, id, delta, moving) {
    const tag = tagIn(d, id);
    if (!tag) return;
    // Moving with its room (all its walls move): a relative label follows the room's centre already.
    if (moving?.some((r) => r.type === 'room' && r.id === id)) return;
    // The label is relative to the room's centre; its tag sits there.
    tag.labelSpec = movedLabelSpec(tag.labelSpec, tag.at, delta);
  },
  rotate(d, id, angle, about) {
    const tag = tagIn(d, id);
    if (!tag) return;
    const spec = { ...(tag.labelSpec ?? {}) };
    const at = labelAnchor(tag.at, spec);
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    // Turning the label about itself only turns its text; turning it with
    // other objects also carries its offset (or fixed position) round.
    if (Math.hypot(at.x - about.x, at.y - about.y) > 1) {
      if (spec.absolute) {
        const x = at.x - about.x;
        const y = at.y - about.y;
        spec.x = about.x + x * c - y * s;
        spec.y = about.y + x * s + y * c;
      } else {
        const x = spec.x ?? 0;
        const y = spec.y ?? 0;
        spec.x = x * c - y * s;
        spec.y = x * s + y * c;
      }
    }
    let deg = (spec.angle ?? 0) + (angle * 180) / Math.PI;
    deg = ((((deg + 180) % 360) + 360) % 360) - 180;
    spec.angle = Math.abs(deg) < 1e-6 ? undefined : Math.round(deg * 100) / 100;
    tag.labelSpec = movedLabelSpec(spec, tag.at, { x: 0, y: 0 });
  },
  drag: (app, id, start) => labelDrag(app, id, start),
  handles(app, id): Handle[] {
    const room = app.store.room(id);
    if (!room) return [];
    return [{ p: roomLabelAnchor(room), kind: 'move', cursor: 'move', drag: (a, start) => labelDrag(a, id, start) ?? { move() {} } }];
  },
  // Double-click: the room's Specification dialog (its LABEL panel holds the label's settings).
  open(app, id) {
    const room = app.store.room(id);
    if (!room) return;
    app.select({ type: 'room', id: tagRoomForEditing(app, room.id) });
    app.runCommand('edit.openObject');
  },
  layerOf: () => 'room-labels',
});
