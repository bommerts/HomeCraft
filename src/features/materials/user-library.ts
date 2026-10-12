// The User Catalog's materials: the user's own library, kept in this
// browser/desktop profile (localStorage) and shown in every plan under
// Library Browser > User Catalog > Materials. Plan materials join it with
// Add to Library [M p.1115]. As in Chief, a plan never depends on the
// library: painting a User Catalog material copies its definition (and its
// image) into the plan, so the plan opens anywhere.

import type { App } from '../../core/app';
import { newId, registerNormalizer, type PlanData } from '../../core/model';
import { materialDefs, registerMaterial } from '../../core/registry';
import { customDef, draftFrom, putCustom, type CustomMaterial } from './custom';

const KEY = 'house-designer:user-materials';

export interface UserImage {
  /** Texture id the material's "asset:<id>" refers to (copied into plans with the same id). */
  id: string;
  name: string;
  dataUrl: string;
  width: number;
  height: number;
}

export interface UserEntry {
  material: CustomMaterial;
  image?: UserImage;
}

let entries: UserEntry[] | null = null;

function storage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

export function userEntries(): UserEntry[] {
  if (entries) return entries;
  entries = [];
  try {
    const raw = storage()?.getItem(KEY);
    const list = raw ? (JSON.parse(raw) as unknown) : [];
    if (Array.isArray(list))
      for (const e of list) if (e && typeof e === 'object' && (e as UserEntry).material?.id?.startsWith('user:')) entries.push(e as UserEntry);
  } catch (err) {
    console.warn('User materials could not be read', err);
  }
  return entries;
}

function persist(): boolean {
  try {
    storage()?.setItem(KEY, JSON.stringify(userEntries()));
    return true;
  } catch (err) {
    console.warn('User materials could not be saved', err);
    return false;
  }
}

/** Image data for a User Catalog texture id (swatches of materials not in the plan yet). */
export function userImage(textureId: string): string | null {
  return userEntries().find((e) => e.image?.id === textureId)?.image?.dataUrl ?? null;
}

/** Register every User Catalog material (at start-up; plan copies replace them while their plan is open). */
export function registerUserLibrary(): void {
  for (const e of userEntries()) if (!materialDefs.get(e.material.id)) registerMaterial(customDef(e.material, undefined, true));
}

/** Is a material (by name and look) already in the User Catalog? */
function findSame(cm: CustomMaterial): UserEntry | undefined {
  const sig = JSON.stringify({ ...customDef(cm), id: '', category: '' });
  return userEntries().find((e) => JSON.stringify({ ...customDef(e.material), id: '', category: '' }) === sig);
}

/** The editable form of any material id: the plan's own definition, else a draft of the registered one. */
export function materialForLibrary(id: string): CustomMaterial | null {
  const def = materialDefs.get(id);
  return def ? draftFrom(def, true) : null;
}

/**
 * Add a material to the User Catalog. `image` is its texture when that is
 * not stored anywhere yet (an image just chosen in Define Material).
 * Returns the User Catalog id.
 */
export function addToLibrary(app: App, source: CustomMaterial, image?: Omit<UserImage, 'id'>): string | null {
  const name = source.name;
  const copy: CustomMaterial = { ...JSON.parse(JSON.stringify(source)), id: `user:${newId('m')}`, basedOn: source.basedOn ?? source.id };
  const entry: UserEntry = { material: copy };
  if (image) {
    const id = newId('txu');
    copy.texture = `asset:${id}`;
    entry.image = { ...image, id };
  }
  const same = findSame(copy);
  if (same) {
    app.ui.toast(`${name} is already in the User Catalog.`);
    return same.material.id;
  }
  if (!entry.image && copy.texture?.startsWith('asset:')) {
    const tex = app.store.data.textures.find((t) => t.id === copy.texture!.slice(6)) ?? userEntries().find((e) => e.image?.id === copy.texture!.slice(6))?.image;
    if (tex) entry.image = { id: tex.id, name: tex.name, dataUrl: tex.dataUrl, width: tex.width, height: tex.height };
  }
  userEntries().push(entry);
  if (!persist()) {
    userEntries().pop();
    app.ui.toast('The User Catalog is full: the material could not be added.', 'error');
    return null;
  }
  registerMaterial(customDef(copy, undefined, true));
  app.ui.toast(`Added ${name} to the User Catalog.`, 'success');
  return copy.id;
}

/**
 * Copy the User Catalog materials a plan paints with into the plan (with
 * their images), so the plan never depends on this computer's library.
 * Runs as a normalizer, inside every edit.
 */
export function adoptUserMaterials(d: PlanData): void {
  const used = new Set<string>();
  for (const m of Object.values(d.materials)) if (typeof m === 'string' && m.startsWith('user:')) used.add(m);
  if (!used.size) return;
  for (const id of used) {
    if (d.customMaterials?.some((c) => c.id === id)) continue;
    const e = userEntries().find((x) => x.material.id === id);
    if (!e) continue;
    putCustom(d, e.material);
    if (e.image && !d.textures.some((t) => t.id === e.image!.id)) {
      const { id: tid, name, dataUrl, width, height } = e.image;
      d.textures.push({ id: tid, name, dataUrl, width, height });
    }
  }
}

registerNormalizer((d) => adoptUserMaterials(d));
