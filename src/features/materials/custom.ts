// Plan materials saved in the plan (plan.customMaterials): made from scratch,
// copied from a library material (Chief's "Copy Selected Material"), made
// from an imported image (plan.textures + a material "asset:<textureId>"),
// blended by the painter, or a plan's own edited definition of a library
// material (same id as the library one: Chief's material definitions are
// plan-specific [M p.1108]).
//
// They are registered with the core material registry while their plan is
// open and dropped again when another plan is loaded: an edited library
// material gets its library definition back, a plan-only material leaves
// the registry (so it never leaks into other plans or the User Catalog).

import type { App } from '../../core/app';
import { newId, registerMigration, type PlanData } from '../../core/model';
import { materialDefs, registerMaterial, type MaterialDef } from '../../core/registry';
import { generatorInfo } from './generators';
import { sanitizePattern, type MaterialPattern } from './material-pattern';
import { hex, toHex, type RGB } from './tex';

/** Chief's Material Classes [M p.1124]: each limits which properties apply. */
export type MaterialClass = 'general' | 'matte' | 'plastic' | 'polished' | 'mirror' | 'metal' | 'translucent' | 'transparent' | 'water';

export const MATERIAL_CLASSES: { id: MaterialClass; label: string }[] = [
  { id: 'general', label: 'General Material' },
  { id: 'matte', label: 'Matte' },
  { id: 'plastic', label: 'Plastic' },
  { id: 'polished', label: 'Polished' },
  { id: 'mirror', label: 'Mirror' },
  { id: 'metal', label: 'Shiny Metal' },
  { id: 'translucent', label: 'Translucent' },
  { id: 'transparent', label: 'Transparent' },
  { id: 'water', label: 'Water' },
];

export interface CustomMaterial {
  /**
   * "custom:<id>", "asset:<textureId>" for a material made from an imported
   * image, "user:<id>" for a copy of a User Catalog material, or a library
   * id for the plan's own definition of that library material.
   */
  id: string;
  name: string;
  /** Optional sub-group under "My Materials" (ignored for edited library materials). */
  category?: string;
  /** Material Color: the pattern's main colour, or the solid colour. */
  color: string;
  /** The pattern's accent colour (grout, mortar, grain...). */
  accent?: string;
  roughness: number;
  metalness: number;
  opacity: number;
  /** Generator id, or "asset:<textureId>". */
  texture?: string;
  textureParams?: Record<string, unknown>;
  /** Real-world size of one texture tile (inches). */
  tile?: [number, number];
  /** Texture origin offset (inches) and angle (degrees, counterclockwise). */
  offset?: [number, number];
  angle?: number;
  bump?: number;
  /**
   * Blend with Texture: a colour multiplied over the texture (imported
   * images always have one, white = none). Absent = no blending.
   */
  tint?: string;
  /** Imported images: the image's average colour. */
  imageColor?: string;
  /** Emissive strength (0 = none) and its colour (default: the material colour). */
  glow?: number;
  emissive?: string;
  transmission?: number;
  doubleSided?: boolean;
  materialClass?: MaterialClass;
  /** Chief's PATTERN panel (Vector Views); absent = derived from the texture. */
  pattern?: MaterialPattern;
  /** Keep Pattern/Texture in Sync: scale, offset and angle edits apply to both. */
  patternSync?: boolean;
  /** Material this was copied from. */
  basedOn?: string;
}

declare module '../../core/model' {
  interface PlanData {
    /** Materials defined in this plan (Materials feature). */
    customMaterials?: CustomMaterial[];
  }
}

export const CUSTOM_CATEGORY = 'My Materials';

const clamp = (x: unknown, lo: number, hi: number, d: number): number => {
  const n = Number(x);
  return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : d;
};
const colorOr = (x: unknown, d: string): string => (typeof x === 'string' && /^#[0-9a-f]{6}$/i.test(x) ? x.toLowerCase() : d);
const CLASS_IDS = new Set(MATERIAL_CLASSES.map((c) => c.id));

/** Validate stored custom materials (unknown keys are kept). */
export function sanitizeCustom(list: unknown): CustomMaterial[] {
  if (!Array.isArray(list)) return [];
  const out: CustomMaterial[] = [];
  const seen = new Set<string>();
  for (const raw of list) {
    if (!raw || typeof raw !== 'object') continue;
    const r = raw as Partial<CustomMaterial>;
    const id = typeof r.id === 'string' && r.id ? r.id : null;
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const cm: CustomMaterial = {
      ...r,
      id,
      name: typeof r.name === 'string' && r.name.trim() ? r.name : 'Custom Material',
      color: colorOr(r.color, '#c8c4bc'),
      roughness: clamp(r.roughness, 0, 1, 0.8),
      metalness: clamp(r.metalness, 0, 1, 0),
      opacity: clamp(r.opacity, 0.02, 1, 1),
    };
    if (Array.isArray(r.tile) && r.tile.length === 2) cm.tile = [clamp(r.tile[0], 0.1, 100000, 48), clamp(r.tile[1], 0.1, 100000, 48)];
    else delete cm.tile;
    if (Array.isArray(r.offset) && r.offset.length === 2) cm.offset = [clamp(r.offset[0], -1e5, 1e5, 0), clamp(r.offset[1], -1e5, 1e5, 0)];
    else delete cm.offset;
    if (r.angle !== undefined) cm.angle = clamp(r.angle, -360, 360, 0);
    if (r.accent !== undefined) cm.accent = colorOr(r.accent, cm.color);
    if (r.tint !== undefined) cm.tint = colorOr(r.tint, '#ffffff');
    if (r.emissive !== undefined) cm.emissive = colorOr(r.emissive, cm.color);
    if (r.materialClass !== undefined && !CLASS_IDS.has(r.materialClass)) delete cm.materialClass;
    if (r.pattern !== undefined) {
      const pat = sanitizePattern(r.pattern);
      if (pat) cm.pattern = pat;
      else delete cm.pattern;
    }
    if (r.patternSync !== undefined) cm.patternSync = !!r.patternSync;
    out.push(cm);
  }
  return out;
}

function multiply(a: string, b: string): string {
  const x = hex(a);
  const y = hex(b);
  return toHex([x[0] * y[0], x[1] * y[1], x[2] * y[2]] as RGB);
}

/** Which Properties a Material Class uses [M p.1124]. */
export function classUses(c: MaterialClass | undefined): { roughness: boolean; metalness: boolean; opacity: boolean; glow: boolean } {
  switch (c ?? 'general') {
    case 'matte':
    case 'plastic':
      return { roughness: true, metalness: false, opacity: false, glow: false };
    case 'polished':
      return { roughness: false, metalness: false, opacity: false, glow: false };
    case 'mirror':
      return { roughness: false, metalness: false, opacity: false, glow: false };
    case 'metal':
      return { roughness: true, metalness: false, opacity: false, glow: false };
    case 'translucent':
      return { roughness: true, metalness: false, opacity: true, glow: true };
    case 'transparent':
    case 'water':
      return { roughness: false, metalness: false, opacity: true, glow: c === 'transparent' };
    default:
      return { roughness: true, metalness: true, opacity: true, glow: true };
  }
}

/** The 3D properties a class gives a material (fixed ones override the stored values). */
function classProps(cm: CustomMaterial): { roughness: number; metalness: number; opacity: number; glow: number; transmission?: number } {
  const glow = cm.glow ?? 0;
  switch (cm.materialClass ?? 'general') {
    case 'matte':
      return { roughness: Math.max(cm.roughness, 0.6), metalness: 0, opacity: 1, glow: 0 };
    case 'plastic':
      return { roughness: cm.roughness, metalness: 0, opacity: 1, glow: 0 };
    case 'polished':
      return { roughness: 0.12, metalness: 0, opacity: 1, glow: 0 };
    case 'mirror':
      return { roughness: 0.02, metalness: 1, opacity: 1, glow: 0 };
    case 'metal':
      return { roughness: cm.roughness, metalness: 1, opacity: 1, glow: 0 };
    case 'translucent':
      return { roughness: cm.roughness, metalness: 0, opacity: cm.opacity, glow };
    case 'transparent':
      return { roughness: 0.04, metalness: 0, opacity: Math.min(cm.opacity, 0.95), glow, transmission: cm.transmission ?? 0.9 };
    case 'water':
      return { roughness: 0.06, metalness: 0, opacity: Math.min(cm.opacity, 0.9), glow: 0, transmission: cm.transmission ?? 0.6 };
    default:
      return { roughness: cm.roughness, metalness: cm.metalness, opacity: cm.opacity, glow, transmission: cm.transmission };
  }
}

/** Library Browser folder of the open plan's own materials: User Catalog > Materials > Plan Materials. */
export const PLAN_CATEGORY = `${CUSTOM_CATEGORY}/Plan Materials`;

/**
 * The registry definition for a material. `base` is the definition it
 * replaces while the plan is open (an edited library material keeps its
 * library category); `library` is for User Catalog materials themselves.
 */
export function customDef(cm: CustomMaterial, base?: MaterialDef, library = false): MaterialDef {
  const p = classProps(cm);
  const root = library ? CUSTOM_CATEGORY : PLAN_CATEGORY;
  const def: MaterialDef = {
    id: cm.id,
    name: cm.name,
    category: base?.category ?? (cm.category ? `${root}/${cm.category}` : root),
    color: cm.color,
    roughness: p.roughness,
    metalness: p.metalness,
  };
  if (p.opacity < 1) {
    def.opacity = p.opacity;
    def.doubleSided = true;
  }
  if (cm.doubleSided) def.doubleSided = true;
  if (cm.pattern) def.pattern = { ...cm.pattern };
  if (p.transmission) def.transmission = p.transmission;
  if (p.glow > 0) {
    def.emissive = cm.emissive ?? cm.color;
    def.emissiveIntensity = p.glow;
  }
  if (cm.texture) {
    def.texture = cm.texture;
    def.tile = cm.tile ?? generatorInfo(cm.texture)?.tile ?? [48, 48];
    if (cm.offset && (cm.offset[0] || cm.offset[1])) def.offset = [cm.offset[0], cm.offset[1]];
    if (cm.angle) def.angle = cm.angle;
    if (cm.bump) def.bump = cm.bump;
    if (cm.texture.startsWith('asset:')) {
      def.tint = cm.tint ?? '#ffffff';
      def.color = multiply(cm.color, def.tint);
    } else {
      const g = generatorInfo(cm.texture);
      // Stored params are complete (a new pattern starts from its defaults); only a bare id gets the defaults.
      const params: Record<string, unknown> = { ...(cm.textureParams ?? g?.defaults ?? {}) };
      if (g) {
        params[g.primary] = cm.color;
        if (g.accent && cm.accent) params[g.accent] = cm.accent;
      }
      def.textureParams = params;
      // Our generators draw the colours themselves; other textures are multiplied by the colour.
      def.tint = cm.tint ?? (g ? '#ffffff' : cm.color);
      if (g && cm.tint) def.color = multiply(cm.color, cm.tint);
    }
  }
  return def;
}

// ---------------------------------------------------------------------------
// Registration while the plan is open

/** Signature of what we registered for each plan material id. */
const registered = new Map<string, string>();
/** The definition each plan material replaced (null = none), restored when the plan lets go of it. */
const replaced = new Map<string, MaterialDef | null>();

const sigOf = (def: MaterialDef | undefined): string => JSON.stringify(def ?? null);

/**
 * Register the plan's materials that changed, and drop the ones it no
 * longer defines (another plan was loaded, a material was deleted, undo):
 * an edited library or User Catalog material gets its own definition back,
 * a plan-only material leaves the registry.
 */
export function syncCustomMaterials(plan: PlanData): void {
  const list = plan.customMaterials ?? [];
  const want = new Set(list.map((m) => m.id));
  for (const id of [...registered.keys()]) {
    if (want.has(id)) continue;
    const orig = replaced.get(id) ?? null;
    registered.delete(id);
    replaced.delete(id);
    if (orig) registerMaterial(orig);
    else materialDefs.remove(id);
  }
  for (const cm of list) {
    const now = materialDefs.get(cm.id);
    if (!registered.has(cm.id)) replaced.set(cm.id, now ?? null);
    else if (sigOf(now) !== registered.get(cm.id)) {
      // Someone registered this id after us (the library loading at start-up): that is the original now.
      replaced.set(cm.id, now ?? null);
    }
    const def = customDef(cm, replaced.get(cm.id) ?? undefined);
    const sig = sigOf(def);
    if (registered.get(cm.id) === sig && sigOf(now) === sig) continue;
    registered.set(cm.id, sig);
    registerMaterial(def);
  }
}

/** The definition a plan material replaced (its library or User Catalog original), if any. */
export function originalDef(id: string): MaterialDef | undefined {
  return registered.has(id) ? (replaced.get(id) ?? undefined) : materialDefs.get(id);
}

/** Is this id a material defined by the open plan only (not in the library or User Catalog)? */
export function isPlanOnly(id: string): boolean {
  return registered.has(id) && !replaced.get(id);
}

/**
 * Register a library (User Catalog) definition. While the open plan has its
 * own copy of that id, the copy stays in the registry and the library
 * definition comes back when the plan lets go of it.
 */
export function registerOriginal(def: MaterialDef): void {
  if (registered.has(def.id)) replaced.set(def.id, def);
  else registerMaterial(def);
}

/**
 * A library (User Catalog) material was deleted: drop it from the registry,
 * or, while the open plan has its own copy, keep the copy as a plan-only
 * material. Re-syncs with `plan`.
 */
export function unregisterOriginal(id: string, plan: PlanData): void {
  if (registered.has(id)) {
    // The copy's folder followed the library definition: it is registered again as a plan material.
    replaced.set(id, null);
    syncCustomMaterials(plan);
  } else materialDefs.remove(id);
}

// Only validate here: migrations also run on plans that are read but not
// opened (Import Defaults, factory settings), which must not touch the
// registry. The feature syncs on every change of the open plan.
registerMigration((d) => {
  if (d.customMaterials !== undefined) d.customMaterials = sanitizeCustom(d.customMaterials);
});

/** How many painted surfaces use a material. */
export function usageCount(plan: PlanData, id: string): number {
  return Object.values(plan.materials).filter((m) => m === id).length;
}

// ---------------------------------------------------------------------------
// Drafts

/** An editable plan material copied from a definition (the copy gets a new id unless `keepId`). */
export function draftFrom(def: MaterialDef, keepId = false): CustomMaterial {
  const existing = planCopyOf(def.id);
  if (existing) {
    const c: CustomMaterial = JSON.parse(JSON.stringify(existing));
    if (!keepId) {
      c.id = `custom:${newId('m')}`;
      c.name = `${def.name} (copy)`;
      c.basedOn = def.id;
      delete c.category;
    }
    return c;
  }
  const g = def.texture && !def.texture.startsWith('asset:') ? generatorInfo(def.texture) : undefined;
  const params = { ...(def.textureParams ?? {}) };
  const main = g ? params[g.primary] : undefined;
  const acc = g?.accent ? params[g.accent] : undefined;
  const cm: CustomMaterial = {
    id: keepId ? def.id : `custom:${newId('m')}`,
    name: keepId ? def.name : `${def.name} (copy)`,
    color: colorOr(main, def.color),
    roughness: def.roughness ?? 0.85,
    metalness: def.metalness ?? 0,
    opacity: def.opacity ?? 1,
    basedOn: def.id,
  };
  if (typeof acc === 'string') cm.accent = colorOr(acc, cm.color);
  if (def.texture) {
    cm.texture = def.texture;
    cm.textureParams = params;
    if (def.tile) cm.tile = [...def.tile];
    if (def.offset) cm.offset = [...def.offset];
    if (def.angle) cm.angle = def.angle;
    if (def.bump) cm.bump = def.bump;
    if (def.texture.startsWith('asset:')) {
      cm.tint = def.tint ?? '#ffffff';
      cm.imageColor = def.color;
    } else if (g) {
      if (def.tint && !/^#f{6}$/i.test(def.tint)) cm.tint = def.tint;
    } else {
      // Another feature's generator: its texture is multiplied by the colour.
      cm.color = def.tint ?? def.color;
    }
  }
  if (def.emissive) {
    cm.glow = def.emissiveIntensity ?? 1;
    cm.emissive = def.emissive;
  }
  if (def.transmission) cm.transmission = def.transmission;
  if (def.doubleSided && (def.opacity ?? 1) >= 1) cm.doubleSided = true;
  if (def.pattern) cm.pattern = { ...def.pattern };
  return cm;
}

/** The open plan's own definition of an id, if it has one. */
let currentPlan: () => PlanData | null = () => null;
export function setPlanSource(fn: () => PlanData | null): void {
  currentPlan = fn;
}
function planCopyOf(id: string): CustomMaterial | undefined {
  return currentPlan()?.customMaterials?.find((m) => m.id === id);
}

export function blankDraft(): CustomMaterial {
  return { id: `custom:${newId('m')}`, name: 'New Material', color: '#c8c4bc', roughness: 0.8, metalness: 0, opacity: 1 };
}

/** A name not used by another material in the plan or library: "Name", "Name 2"... */
export function uniqueName(base: string, except?: string): string {
  const taken = new Set(materialDefs.all().filter((d) => d.id !== except).map((d) => d.name.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  const stem = base.replace(/\s+\d+$/, '');
  for (let i = 2; ; i++) if (!taken.has(`${stem} ${i}`.toLowerCase())) return `${stem} ${i}`;
}

// ---------------------------------------------------------------------------
// Saving

/** Add or replace a plan material (one undo step, or part of an open transaction). */
export function saveCustomMaterial(app: App, cm: CustomMaterial): void {
  app.store.commit((plan) => putCustom(plan, cm));
}

/** Add or replace a plan material inside a commit. */
export function putCustom(plan: PlanData, cm: CustomMaterial): void {
  const list = (plan.customMaterials ??= []);
  const i = list.findIndex((x) => x.id === cm.id);
  const copy = JSON.parse(JSON.stringify(cm)) as CustomMaterial;
  if (i >= 0) list[i] = copy;
  else list.push(copy);
}

/** Delete a plan material; surfaces painted with it go back to their defaults. */
export async function deleteCustomMaterial(app: App, id: string): Promise<boolean> {
  const cm = app.store.data.customMaterials?.find((x) => x.id === id);
  if (!cm) return false;
  const n = usageCount(app.store.data, id);
  const msg = n ? `Delete "${cm.name}"? ${n} painted surface${n === 1 ? '' : 's'} will go back to their default material.` : `Delete "${cm.name}"?`;
  if (!(await app.ui.confirm(msg, 'Delete'))) return false;
  app.store.commit((plan) => {
    plan.customMaterials = (plan.customMaterials ?? []).filter((x) => x.id !== id);
    for (const [k, m] of Object.entries(plan.materials)) if (m === id) delete plan.materials[k];
  });
  return true;
}

// ---------------------------------------------------------------------------
// Imported images

const MAX_SIDE = 1024;

export const IMAGE_FILTERS = [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp'] }];

function mimeOf(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase() ?? '';
  return ext === 'png' ? 'image/png' : ext === 'webp' ? 'image/webp' : ext === 'gif' ? 'image/gif' : ext === 'bmp' ? 'image/bmp' : 'image/jpeg';
}

export function prettyName(file: string): string {
  const base = file.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ').trim();
  return base ? base.charAt(0).toUpperCase() + base.slice(1) : 'Imported Texture';
}

export interface PreparedImage {
  dataUrl: string;
  width: number;
  height: number;
  average: string;
}

/** Decode, downscale (longest side ≤ 1024 px) and JPEG-encode an image file; also its average colour. */
export async function prepareImage(data: ArrayBuffer, name: string): Promise<PreparedImage> {
  const blob = new Blob([data], { type: mimeOf(name) });
  const bmp = await createImageBitmap(blob);
  const k = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * k));
  const h = Math.max(1, Math.round(bmp.height * k));
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = c.getContext('2d')!;
  g.fillStyle = '#ffffff';
  g.fillRect(0, 0, w, h);
  g.imageSmoothingQuality = 'high';
  g.drawImage(bmp, 0, 0, w, h);
  bmp.close();
  return { dataUrl: c.toDataURL('image/jpeg', 0.88), width: w, height: h, average: averageColor(c) };
}

/** The average colour of an image (Chief's "Set Material Color Using Texture"). */
export function averageColor(src: CanvasImageSource): string {
  const s = document.createElement('canvas');
  s.width = 8;
  s.height = 8;
  const sg = s.getContext('2d')!;
  sg.drawImage(src, 0, 0, 8, 8);
  const px = sg.getImageData(0, 0, 8, 8).data;
  let r = 0;
  let gg = 0;
  let b = 0;
  for (let i = 0; i < px.length; i += 4) {
    r += px[i];
    gg += px[i + 1];
    b += px[i + 2];
  }
  const n = px.length / 4;
  return toHex([r / n / 255, gg / n / 255, b / n / 255]);
}

/** Store an image in the plan (outside undo, like Chief's texture files) and return its asset texture id. */
export function addTextureAsset(app: App, name: string, img: PreparedImage, tile: [number, number]): string {
  const texId = newId('tx');
  app.store.mutateWithoutHistory((d) => d.textures.push({ id: texId, name, dataUrl: img.dataUrl, width: tile[0], height: tile[1] }));
  return `asset:${texId}`;
}

/** Imported images no plan material uses any more. */
export function unusedTextures(plan: PlanData): string[] {
  const used = new Set((plan.customMaterials ?? []).map((m) => m.texture).filter((t): t is string => !!t?.startsWith('asset:')));
  for (const def of materialDefs.all()) if (def.texture?.startsWith('asset:') && !registered.has(def.id) && !def.id.startsWith('asset:') && !def.id.startsWith('custom:')) used.add(def.texture);
  return plan.textures.filter((t) => !used.has(`asset:${t.id}`)).map((t) => t.id);
}
