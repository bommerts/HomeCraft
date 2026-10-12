// Replace Moldings (Build > Trim > Replace Moldings [M p.969]): choose a
// molding profile in the Select Library Object dialog, then click a molding
// in a 3D view to give it that profile — a room's base, chair rail or crown,
// or a molding polyline's profile. In the plan, clicking a room replaces its
// moldings of the profile's type. Each click is one undoable step.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { ensureRoomTag, type PlanData } from '../../core/model';
import { registerPick3D, registerTool, type EntityRef } from '../../core/registry';
import { hitTest } from '../../core/render2d';
import { pickProfile } from './editor';
import { trimIcon } from './icons';
import { roomMoldingList } from './plan';
import { profileById, type MoldingProfile } from './profiles';
import { TYPE_LABEL, validList, type MoldingItem, type MoldingType } from './settings';

const TOOL = 'moldings.replace';

/** The profile chosen for this use of the tool (null while choosing). */
let chosen: string | null = null;
let choosing = false;

const typeOf = (p: MoldingProfile): MoldingType => (p.kind === 'crown' ? 'crown' : p.kind === 'chair' ? 'chair' : 'base');

/** An item given a new profile (its type, offsets and position stay; its size becomes the profile's). */
export function replacedItem(item: MoldingItem, p: MoldingProfile): MoldingItem {
  const out: MoldingItem = { ...item, profile: p.id, height: p.size };
  delete out.width;
  return out;
}

/** Replace item `index` (or, when null, every item of the profile's type) of a list; returns how many changed. */
export function replaceInList(list: MoldingItem[], index: number | null, p: MoldingProfile): number {
  let n = 0;
  list.forEach((item, i) => {
    if (index === null ? item.type !== typeOf(p) : i !== index) return;
    if (item.profile === p.id && Math.abs(item.height - p.size) < 1e-9) return;
    list[i] = replacedItem(item, p);
    n++;
  });
  return n;
}

function replaceRoom(app: App, roomId: string, index: number | null, p: MoldingProfile): number {
  const room = app.store.room(roomId);
  if (!room) return 0;
  const list = roomMoldingList(app.store, room).map((m) => ({ ...m }));
  const n = replaceInList(list, index, p);
  if (!n) return 0;
  app.store.commit((d: PlanData) => {
    const tag = ensureRoomTag(d, room);
    tag.moldingList = list;
    delete tag.moldings;
  });
  return n;
}

function replacePolyline(app: App, id: string, index: number | null, p: MoldingProfile): number {
  const pl = (app.store.data.moldingPolylines ?? []).find((x) => x.id === id);
  if (!pl) return 0;
  const list = validList(pl.items);
  const n = replaceInList(list, index ?? (list.length === 1 ? 0 : null), p);
  if (!n) return 0;
  app.store.commit((d) => {
    const cur = (d.moldingPolylines ?? []).find((x) => x.id === id);
    if (cur) cur.items = list;
  });
  return n;
}

function replaceAt(app: App, ref: EntityRef, index: number | null): void {
  const p = profileById(chosen ?? undefined);
  if (!p) return;
  const n = ref.type === 'room' ? replaceRoom(app, ref.id, index, p) : ref.type === 'molding-polyline' ? replacePolyline(app, ref.id, index, p) : 0;
  if (n) app.ui.toast(`Replaced with ${p.label}.`, 'success');
  else if (ref.type === 'room' && index === null) app.ui.toast(`This room has no ${TYPE_LABEL[typeOf(p)].toLowerCase()} to replace.`);
  else app.ui.toast(`That molding already uses ${p.label}.`);
}

function choose(app: App): void {
  if (choosing) return;
  choosing = true;
  chosen = null;
  void pickProfile('Replace Moldings: Select Library Object', undefined).then((id) => {
    choosing = false;
    if (app.tool !== TOOL) return;
    if (!id) {
      app.setTool('select');
      return;
    }
    chosen = id;
    app.ui.setHint(hint());
  });
}

function hint(): string {
  const p = profileById(chosen ?? undefined);
  return p
    ? `Replace Moldings with ${p.label}: click a molding in a 3D view (in the plan, a room or molding polyline). Esc ends.`
    : 'Replace Moldings: choose a molding profile from the library.';
}

registerTool({
  id: TOOL,
  label: 'Replace Moldings',
  menu: 'Build/Trim',
  order: 7,
  views: ['plan', '3d'],
  icon: trimIcon(TOOL),
  description: 'Choose a molding profile from the library, then click moldings in a 3D view to replace their profile.',
  hint: () => hint(),
  activate(app) {
    choose(app);
  },
  deactivate() {
    chosen = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0 || !chosen) return;
    const prims = app.editor.prims.filter((x) => x.ref && (x.ref.type === 'room' || x.ref.type === 'molding-polyline'));
    const hit = hitTest(prims, e.p as Vec2, 4 / app.editor.zoom, app.editor.zoom);
    if (!hit?.ref) {
      app.ui.toast('Click a room or a molding polyline (or a molding in a 3D view).');
      return;
    }
    replaceAt(app, hit.ref, null);
  },
});

registerPick3D({
  id: 'moldings.replace',
  pick(app, hit) {
    if (app.tool !== TOOL) return false;
    if (!chosen) return true;
    const u = hit.object.userData as { ref?: EntityRef; moldingIndex?: number };
    if (!u.ref || typeof u.moldingIndex !== 'number') {
      app.ui.toast('Click a molding: a base, chair rail or crown, or a molding polyline.');
      return true;
    }
    replaceAt(app, u.ref, u.moldingIndex);
    return true;
  },
});
