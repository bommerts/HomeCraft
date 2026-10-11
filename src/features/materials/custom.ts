// Custom materials saved in the plan (plan.customMaterials): made from
// scratch, copied from a library material (Chief's "Copy Selected
// Material"), or from an imported image (plan.textures + a material
// "asset:<textureId>"). They are registered with the core material registry
// whenever the plan loads or changes (so undo/redo and save/load work).

import type { App } from '../../core/app';
import { newId, registerMigration, type PlanData } from '../../core/model';
import { materialDefs, registerMaterial, type Field, type MaterialDef } from '../../core/registry';
import { formatLength } from '../../core/units';
import { generatorInfo, generatorList } from './generators';
import { hex, toHex, type RGB } from './tex';
import { renderSwatch } from './thumbs';

export interface CustomMaterial {
  /** "custom:<id>", or "asset:<textureId>" for a material made from an imported image. */
  id: string;
  name: string;
  /** Optional sub-group under "My Materials". */
  category?: string;
  /** Main colour (the pattern's main colour, or the solid colour). */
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
  bump?: number;
  /** Imported images: colour blended (multiplied) with the image, and the image's average colour. */
  tint?: string;
  imageColor?: string;
  /** Glow strength (0 = none); glows in its own colour. */
  glow?: number;
  /** Library material this was copied from. */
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
    if (r.accent !== undefined) cm.accent = colorOr(r.accent, cm.color);
    if (r.tint !== undefined) cm.tint = colorOr(r.tint, '#ffffff');
    out.push(cm);
  }
  return out;
}

function multiply(a: string, b: string): string {
  const x = hex(a);
  const y = hex(b);
  return toHex([x[0] * y[0], x[1] * y[1], x[2] * y[2]] as RGB);
}

/** The registry definition for a custom material. */
export function customDef(cm: CustomMaterial): MaterialDef {
  const def: MaterialDef = {
    id: cm.id,
    name: cm.name,
    category: cm.category ? `${CUSTOM_CATEGORY}/${cm.category}` : CUSTOM_CATEGORY,
    color: cm.color,
    roughness: cm.roughness,
    metalness: cm.metalness,
  };
  if (cm.opacity < 1) {
    def.opacity = cm.opacity;
    def.doubleSided = true;
  }
  if (cm.glow && cm.glow > 0) {
    def.emissive = cm.color;
    def.emissiveIntensity = cm.glow;
  }
  if (cm.texture) {
    def.texture = cm.texture;
    def.tile = cm.tile ?? generatorInfo(cm.texture)?.tile ?? [48, 48];
    if (cm.bump) def.bump = cm.bump;
    if (cm.texture.startsWith('asset:')) {
      def.tint = cm.tint ?? '#ffffff';
      def.color = multiply(cm.imageColor ?? cm.color, def.tint);
    } else {
      const g = generatorInfo(cm.texture);
      const params: Record<string, unknown> = { ...(g?.defaults ?? {}), ...(cm.textureParams ?? {}) };
      if (g) {
        params[g.primary] = cm.color;
        if (g.accent && cm.accent) params[g.accent] = cm.accent;
      }
      def.textureParams = params;
      def.tint = '#ffffff';
    }
  }
  return def;
}

const registered = new Map<string, string>();

/** Register (or re-register) the plan's custom materials that changed. */
export function syncCustomMaterials(plan: PlanData): void {
  for (const cm of plan.customMaterials ?? []) {
    const def = customDef(cm);
    const sig = JSON.stringify(def);
    if (registered.get(cm.id) === sig) continue;
    registered.set(cm.id, sig);
    registerMaterial(def);
  }
}

registerMigration((d) => {
  if (d.customMaterials === undefined) return;
  d.customMaterials = sanitizeCustom(d.customMaterials);
  syncCustomMaterials(d);
});

/** How many painted surfaces use a material. */
export function usageCount(plan: PlanData, id: string): number {
  return Object.values(plan.materials).filter((m) => m === id).length;
}

// ---------------------------------------------------------------------------
// Editing

/** A new custom material copied from a library (or custom) material. */
export function draftFrom(def: MaterialDef): CustomMaterial {
  const g = def.texture && !def.texture.startsWith('asset:') ? generatorInfo(def.texture) : undefined;
  const params = { ...(def.textureParams ?? {}) };
  const main = g ? params[g.primary] : undefined;
  const acc = g?.accent ? params[g.accent] : undefined;
  const cm: CustomMaterial = {
    id: `custom:${newId('m')}`,
    name: `${def.name} (copy)`,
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
    cm.tile = def.tile ? [...def.tile] : undefined;
    cm.bump = def.bump;
    if (def.texture.startsWith('asset:')) {
      cm.tint = def.tint ?? '#ffffff';
      cm.imageColor = def.color;
    }
  }
  if (def.emissive) cm.glow = def.emissiveIntensity ?? 1;
  return cm;
}

export function blankDraft(): CustomMaterial {
  return { id: `custom:${newId('m')}`, name: 'New Material', color: '#c8c4bc', roughness: 0.8, metalness: 0, opacity: 1 };
}

/**
 * The Define Material dialog: edit a draft (new, copied or existing) and
 * save it into the plan as one undo step. Resolves the material id, or null
 * if cancelled. `existing` true shows a Delete button.
 */
export async function editMaterialDialog(app: App, draft: CustomMaterial, existing: boolean): Promise<string | null> {
  const d: CustomMaterial = JSON.parse(JSON.stringify(draft));
  // A copied or existing material keeps its colours when the pattern changes.
  let colorTouched = existing || !!draft.basedOn;
  let accentTouched = colorTouched;
  const preview = document.createElement('canvas');
  preview.className = 'mat-edit-preview';
  const fieldsBox = document.createElement('div');
  fieldsBox.className = 'mat-edit-fields';
  const caption = document.createElement('div');
  caption.className = 'mat-edit-caption muted';

  const refreshPreview = (): void => {
    const c = renderSwatch(customDef(d), 128);
    preview.width = c.width;
    preview.height = c.height;
    preview.getContext('2d')!.drawImage(c, 0, 0);
    const def = customDef(d);
    caption.textContent = def.tile ? `One tile: ${formatLength(def.tile[0])} × ${formatLength(def.tile[1])}` : 'Solid colour';
  };

  const isAsset = (): boolean => !!d.texture?.startsWith('asset:');

  const fields = (): Field[] => {
    const g = d.texture && !isAsset() ? generatorInfo(d.texture) : undefined;
    const out: Field[] = [
      { kind: 'text', label: 'Name', value: d.name, set: (v) => (d.name = v.trim() || d.name) },
      { kind: 'text', label: 'Group', value: d.category ?? '', set: (v) => (d.category = v.trim() || undefined) },
    ];
    const patterns = [{ value: '', label: 'Solid colour' }, ...generatorList().map((x) => ({ value: x.id, label: x.label }))];
    if (isAsset()) patterns.unshift({ value: d.texture!, label: 'Imported image' });
    out.push({
      kind: 'select',
      label: 'Pattern',
      value: d.texture ?? '',
      options: patterns,
      set: (v) => {
        if (!v) {
          delete d.texture;
          delete d.textureParams;
          delete d.tile;
          delete d.bump;
        } else if (v !== d.texture) {
          const info = generatorInfo(v);
          d.texture = v;
          if (info) {
            d.textureParams = { ...info.defaults };
            d.tile = [...info.tile];
            d.bump = info.bump;
            // Start from the pattern's own colours unless the user already chose some.
            if (!colorTouched && typeof info.defaults[info.primary] === 'string') d.color = String(info.defaults[info.primary]);
            if (!accentTouched && info.accent && typeof info.defaults[info.accent] === 'string') d.accent = String(info.defaults[info.accent]);
          }
        }
        renderBody();
      },
    });
    if (isAsset()) out.push({ kind: 'color', label: 'Blend colour', value: d.tint ?? '#ffffff', set: (v) => ((d.tint = v), refreshPreview()) });
    else out.push({ kind: 'color', label: 'Colour', value: d.color, set: (v) => ((d.color = v), (colorTouched = true), refreshPreview()) });
    if (g?.accent) out.push({ kind: 'color', label: g.accentLabel ?? 'Accent', value: d.accent ?? d.color, set: (v) => ((d.accent = v), (accentTouched = true), refreshPreview()) });
    if (d.texture) {
      const tile = d.tile ?? [48, 48];
      out.push(
        { kind: 'length', label: 'Tile width', value: tile[0], min: 0.25, set: (v) => ((d.tile = [v, (d.tile ?? tile)[1]]), refreshPreview()) },
        { kind: 'length', label: 'Tile height', value: tile[1], min: 0.25, set: (v) => ((d.tile = [(d.tile ?? tile)[0], v]), refreshPreview()) },
        { kind: 'number', label: 'Bump', value: d.bump ?? 0, min: 0, max: 3, step: 0.05, set: (v) => ((d.bump = v), refreshPreview()) },
      );
    }
    out.push(
      { kind: 'number', label: 'Roughness', value: d.roughness, min: 0, max: 1, step: 0.05, set: (v) => ((d.roughness = v), refreshPreview()) },
      { kind: 'number', label: 'Metalness', value: d.metalness, min: 0, max: 1, step: 0.05, set: (v) => ((d.metalness = v), refreshPreview()) },
      { kind: 'number', label: 'Opacity', value: d.opacity, min: 0.02, max: 1, step: 0.05, set: (v) => ((d.opacity = v), refreshPreview()) },
      { kind: 'number', label: 'Glow', value: d.glow ?? 0, min: 0, max: 5, step: 0.1, set: (v) => ((d.glow = v || undefined), refreshPreview()) },
    );
    return out;
  };

  const renderBody = (): void => {
    fieldsBox.replaceChildren();
    app.ui.renderFields(fieldsBox, fields());
    refreshPreview();
  };

  const buttons = [
    ...(existing ? [{ id: 'delete', label: 'Delete', danger: true }] : []),
    { id: 'cancel', label: 'Cancel' },
    { id: 'ok', label: existing ? 'Save' : 'Create', primary: true },
  ];
  const result = await app.ui.dialog({
    title: existing ? 'Define Material' : 'New Material',
    width: '600px',
    body: (el) => {
      const wrap = document.createElement('div');
      wrap.className = 'mat-edit';
      const left = document.createElement('div');
      left.className = 'mat-edit-left';
      left.append(preview, caption);
      wrap.append(left, fieldsBox);
      el.append(wrap);
      renderBody();
    },
    buttons,
  });
  if (result === 'delete') return (await deleteCustomMaterial(app, d.id)) ? null : d.id;
  if (result !== 'ok') return null;
  saveCustomMaterial(app, d);
  return d.id;
}

/** Add or replace a custom material in the plan (one undo step). */
export function saveCustomMaterial(app: App, cm: CustomMaterial): void {
  app.store.commit((plan) => {
    const list = (plan.customMaterials ??= []);
    const i = list.findIndex((x) => x.id === cm.id);
    const copy = JSON.parse(JSON.stringify(cm)) as CustomMaterial;
    if (i >= 0) list[i] = copy;
    else list.push(copy);
  });
}

/** Delete a custom material; surfaces painted with it go back to their defaults. */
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
// Importing textures

const IMAGE_FILTERS = [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp'] }];
const MAX_SIDE = 1024;

/** File > pick an image > size it > a new material using it. Resolves the material id or null. */
export async function importTexture(app: App): Promise<string | null> {
  const f = await app.files.open(IMAGE_FILTERS, true);
  if (!f?.data) return null;
  return importTextureData(app, f.name, f.data);
}

function mimeOf(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase() ?? '';
  return ext === 'png' ? 'image/png' : ext === 'webp' ? 'image/webp' : ext === 'gif' ? 'image/gif' : ext === 'bmp' ? 'image/bmp' : 'image/jpeg';
}

function prettyName(file: string): string {
  const base = file.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ').trim();
  return base ? base.charAt(0).toUpperCase() + base.slice(1) : 'Imported Texture';
}

/** Decode, downscale (longest side ≤ 1024 px) and JPEG-encode an image file; also its average colour. */
export async function prepareImage(data: ArrayBuffer, name: string): Promise<{ dataUrl: string; width: number; height: number; average: string }> {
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
  const dataUrl = c.toDataURL('image/jpeg', 0.88);
  const s = document.createElement('canvas');
  s.width = 8;
  s.height = 8;
  const sg = s.getContext('2d')!;
  sg.drawImage(c, 0, 0, 8, 8);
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
  return { dataUrl, width: w, height: h, average: toHex([r / n / 255, gg / n / 255, b / n / 255]) };
}

/** Import image bytes as a texture asset plus a material, after asking for its real-world size. */
export async function importTextureData(app: App, fileName: string, data: ArrayBuffer, ask = true): Promise<string | null> {
  let img: Awaited<ReturnType<typeof prepareImage>>;
  try {
    img = await prepareImage(data, fileName);
  } catch {
    app.ui.toast("That file couldn't be read as an image.", 'error');
    return null;
  }
  const aspect = img.height / img.width;
  const s = { name: prettyName(fileName), width: 48, height: Math.round(48 * aspect * 100) / 100, lock: true, tint: '#ffffff', roughness: 0.8, bump: 0.3 };
  if (ask) {
    const box = document.createElement('div');
    box.className = 'mat-edit-fields';
    const render = (): void => {
      box.replaceChildren();
      app.ui.renderFields(box, [
        { kind: 'text', label: 'Name', value: s.name, set: (v) => (s.name = v.trim() || s.name) },
        {
          kind: 'length',
          label: 'Real width',
          value: s.width,
          min: 0.25,
          set: (v) => {
            s.width = v;
            if (s.lock) s.height = Math.round(v * aspect * 100) / 100;
            render();
          },
        },
        {
          kind: 'length',
          label: 'Real height',
          value: s.height,
          min: 0.25,
          set: (v) => {
            s.height = v;
            if (s.lock) s.width = Math.round((v / aspect) * 100) / 100;
            render();
          },
        },
        { kind: 'checkbox', label: 'Keep the image proportions', value: s.lock, set: (v) => (s.lock = v) },
        { kind: 'color', label: 'Blend colour', value: s.tint, set: (v) => (s.tint = v) },
        { kind: 'number', label: 'Roughness', value: s.roughness, min: 0, max: 1, step: 0.05, set: (v) => (s.roughness = v) },
        { kind: 'number', label: 'Bump', value: s.bump, min: 0, max: 3, step: 0.05, set: (v) => (s.bump = v) },
      ]);
    };
    const r = await app.ui.dialog({
      title: 'Import Texture',
      width: '560px',
      body: (el) => {
        const wrap = document.createElement('div');
        wrap.className = 'mat-edit';
        const left = document.createElement('div');
        left.className = 'mat-edit-left';
        const im = document.createElement('img');
        im.src = img.dataUrl;
        im.className = 'mat-edit-preview';
        const cap = document.createElement('div');
        cap.className = 'mat-edit-caption muted';
        cap.textContent = `${img.width} × ${img.height} px. Enter the real-world size one copy of the image covers.`;
        left.append(im, cap);
        wrap.append(left, box);
        el.append(wrap);
        render();
      },
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'ok', label: 'Import', primary: true },
      ],
    });
    if (r !== 'ok') return null;
  }
  const texId = newId('tx');
  // Images are kept out of undo history (core: plan.textures); the material is undoable.
  app.store.mutateWithoutHistory((d) => d.textures.push({ id: texId, name: s.name, dataUrl: img.dataUrl, width: s.width, height: s.height }));
  const cm: CustomMaterial = {
    id: `asset:${texId}`,
    name: s.name,
    category: 'Imported',
    color: img.average,
    imageColor: img.average,
    tint: s.tint,
    roughness: s.roughness,
    metalness: 0,
    opacity: 1,
    texture: `asset:${texId}`,
    tile: [s.width, s.height],
    bump: s.bump || undefined,
  };
  saveCustomMaterial(app, cm);
  return cm.id;
}

/** Imported images no custom material uses any more. */
export function unusedTextures(plan: PlanData): string[] {
  const used = new Set((plan.customMaterials ?? []).map((m) => m.texture).filter((t): t is string => !!t?.startsWith('asset:')));
  for (const def of materialDefs.all()) if (def.texture?.startsWith('asset:') && !def.id.startsWith('asset:') && !def.id.startsWith('custom:')) used.add(def.texture);
  return plan.textures.filter((t) => !used.has(`asset:${t.id}`)).map((t) => t.id);
}
