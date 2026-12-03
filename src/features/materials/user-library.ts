// The User Catalog's materials: the user's own library, kept in this
// browser/desktop profile (localStorage) and shown in every plan under
// Library Browser > User Catalog > Materials. Plan materials join it with
// Add to Library [M p.1115]. As in Chief, a plan never depends on the
// library: painting a User Catalog material copies its definition (and its
// image) into the plan, so the plan opens anywhere.

import type { App } from '../../core/app';
import { newId, registerNormalizer, type PlanData } from '../../core/model';
import { materialDefs, registerMaterial } from '../../core/registry';
import { customDef, draftFrom, putCustom, registerOriginal, unregisterOriginal, type CustomMaterial } from './custom';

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

type AddResult = { id: string; added: boolean } | { id: null; added: false; full: true };

/** Add one material to the User Catalog (no messages). `folder` files it in a sub-folder. */
function addEntry(app: App, source: CustomMaterial, image?: Omit<UserImage, 'id'>, folder?: string, deferPersist = false): AddResult {
  const copy: CustomMaterial = { ...JSON.parse(JSON.stringify(source)), id: `user:${newId('m')}`, basedOn: source.basedOn ?? source.id };
  if (folder !== undefined) copy.category = folder;
  const entry: UserEntry = { material: copy };
  if (image) {
    const id = newId('txu');
    copy.texture = `asset:${id}`;
    entry.image = { ...image, id };
  }
  const same = findSame(copy);
  if (same) return { id: same.material.id, added: false };
  if (!entry.image && copy.texture?.startsWith('asset:')) {
    const tex = app.store.data.textures.find((t) => t.id === copy.texture!.slice(6)) ?? userEntries().find((e) => e.image?.id === copy.texture!.slice(6))?.image;
    if (tex) entry.image = { id: tex.id, name: tex.name, dataUrl: tex.dataUrl, width: tex.width, height: tex.height };
  }
  userEntries().push(entry);
  if (!deferPersist) {
    if (!persist()) {
      userEntries().pop();
      return { id: null, added: false, full: true };
    }
    registerMaterial(customDef(copy, undefined, true));
  }
  return { id: copy.id, added: true };
}

/**
 * Add a material to the User Catalog. `image` is its texture when that is
 * not stored anywhere yet (an image just chosen in Define Material).
 * Returns the User Catalog id.
 */
export function addToLibrary(app: App, source: CustomMaterial, image?: Omit<UserImage, 'id'>): string | null {
  const r = addEntry(app, source, image);
  if (!r.id) app.ui.toast('The User Catalog is full: the material could not be added.', 'error');
  else if (!r.added) app.ui.toast(`${source.name} is already in the User Catalog.`);
  else app.ui.toast(`Added ${source.name} to the User Catalog.`, 'success');
  return r.id;
}

/**
 * 3D > Materials > Create Plan Materials Library [M p.1113]: every material
 * the plan uses goes into a User Catalog folder named after the plan.
 * Returns how many were added.
 */
export function createPlanMaterialsLibrary(app: App, ids: string[], planName: string): number {
  const folder = planName.replace(/\.[^.]+$/, '').replace(/\//g, '-').trim() || 'Untitled';
  const list = userEntries();
  const startLen = list.length;
  for (const id of ids) {
    const cm = materialForLibrary(id);
    if (!cm) continue;
    addEntry(app, cm, undefined, folder, true);
  }
  const staged = list.slice(startLen);
  if (staged.length && !persist()) {
    // Batch exceeded quota: roll back and add one by one so as many as fit are saved.
    list.length = startLen;
    let added = 0;
    for (const id of ids) {
      const cm = materialForLibrary(id);
      if (!cm) continue;
      const r = addEntry(app, cm, undefined, folder);
      if (!r.id) {
        app.ui.toast(`The User Catalog is full: ${added} of ${ids.length} materials were added.`, 'error');
        return added;
      }
      if (r.added) added++;
    }
    app.ui.toast(added ? `Added ${added} material${added === 1 ? '' : 's'} to User Catalog > Materials > ${folder}.` : 'Every plan material is already in the User Catalog.', added ? 'success' : 'info');
    return added;
  }
  for (const entry of staged) registerMaterial(customDef(entry.material, undefined, true));
  const added = staged.length;
  app.ui.toast(added ? `Added ${added} material${added === 1 ? '' : 's'} to User Catalog > Materials > ${folder}.` : 'Every plan material is already in the User Catalog.', added ? 'success' : 'info');
  return added;
}

/** Delete a material from the User Catalog. Plans that use it keep their own copy. */
export async function deleteFromLibrary(app: App, id: string): Promise<boolean> {
  const list = userEntries();
  const i = list.findIndex((e) => e.material.id === id);
  if (i < 0) return false;
  const name = list[i].material.name;
  if (!(await app.ui.confirm(`Delete "${name}" from the User Catalog? Plans that use it keep their own copy.`, 'Delete'))) return false;
  const [gone] = list.splice(i, 1);
  if (!persist()) {
    list.splice(i, 0, gone);
    app.ui.toast('The User Catalog could not be saved.', 'error');
    return false;
  }
  unregisterOriginal(id, app.store.data);
  app.ui.toast(`Deleted ${name} from the User Catalog.`, 'success');
  return true;
}

/** Open Object on a User Catalog material: edit it in Define Material (the library entry, not a plan copy). */
export async function editLibraryMaterial(app: App, id: string): Promise<boolean> {
  const entry = userEntries().find((e) => e.material.id === id);
  if (!entry) return false;
  let newImage: UserImage | null = null;
  const { defineMaterialDialog } = await import('./define');
  const out = await defineMaterialDialog(app, JSON.parse(JSON.stringify(entry.material)), {
    note: 'User Catalog material: changes apply to the library. Plans that already use it keep their own copy.',
    storeImage: (name, img, tile) => {
      newImage = { id: newId('txu'), name, dataUrl: img.dataUrl, width: tile[0], height: tile[1] };
      return newImage.id;
    },
  });
  if (!out) return false;
  const before = JSON.stringify(entry);
  out.id = id;
  entry.material = out;
  if (newImage) entry.image = newImage;
  else if (!out.texture?.startsWith('asset:') || out.texture.slice(6) !== entry.image?.id) delete entry.image;
  if (!persist()) {
    const prev = JSON.parse(before) as UserEntry;
    entry.material = prev.material;
    if (prev.image) entry.image = prev.image;
    else delete entry.image;
    app.ui.toast('The User Catalog could not be saved.', 'error');
    return false;
  }
  registerOriginal(customDef(out, undefined, true));
  return true;
}

/** Library Browser contextual menu rows for a material (User Catalog ones can be opened and deleted). */
export function libraryItemActions(app: App, id: string): { label: string; run: () => void; separator?: boolean }[] {
  if (!userEntries().some((e) => e.material.id === id)) return [];
  return [
    { label: 'Open Object…', separator: true, run: () => void editLibraryMaterial(app, id) },
    { label: 'Delete', run: () => void deleteFromLibrary(app, id) },
  ];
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
