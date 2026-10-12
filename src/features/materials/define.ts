// Chief Architect's Define Material dialog [M p.1117-1125] as a paneled
// dialog: GENERAL (name, group, Material Color), PATTERN (the line pattern
// of Vector Views: type, colours, line weight, Shading Contrast, scale,
// offsets and angle, with a square Pattern Preview), TEXTURE (procedural
// pattern or an image file via Browse…, scale with Retain Aspect Ratio,
// X/Y position and angle, Blend with Texture, Set Material Color Using
// Texture, bump map) and PROPERTIES (Material Class and the settings it
// allows), with a live 3D preview on the right. Keep Pattern/Texture in
// Sync carries scale, offset and angle edits from one to the other.
//
// The dialog only edits a draft; callers decide what OK does (save the
// plan material, apply it in a painter scope...).

import type { App } from '../../core/app';
import type { Field } from '../../core/registry';
import { dialogButton } from '../../core/ui/dialog';
import type { PanelDef } from '../../core/ui/paneled';
import { PaneledDialog } from '../../core/ui/paneled';
import { formatLength } from '../../core/units';
import {
  addTextureAsset,
  averageColor,
  blankDraft,
  classUses,
  CUSTOM_CATEGORY,
  customDef,
  IMAGE_FILTERS,
  MATERIAL_CLASSES,
  originalDef,
  prepareImage,
  prettyName,
  putCustom,
  type CustomMaterial,
  type MaterialClass,
  type PreparedImage,
} from './custom';
import { generatorInfo, generatorList } from './generators';
import {
  drawPatternPreview,
  materialPattern,
  PATTERN_DEFAULTS,
  PATTERN_TYPES,
  patternTypeInfo,
  scalePattern,
  withPatternType,
  type MaterialPattern,
  type PatternType,
} from './material-pattern';
import { textureCanvas } from './texgen';
import { MaterialPreview } from './preview3d';
import { renderSwatch } from './thumbs';
import { addToLibrary, userImage } from './user-library';

export interface DefineOptions {
  /** Dialog title; Chief's is always "Define Material". */
  title?: string;
  /** A line above the first panel, e.g. how widely the change applies. */
  note?: string;
  /** An image to start with (Import Texture as Material): stored in the plan on OK. */
  image?: { prepared: PreparedImage; name: string };
  /**
   * Where an image chosen with Browse… goes on OK, returning its texture id
   * (User Catalog materials keep theirs in the library). Default: the plan.
   * Editing a library entry also hides Add to Library.
   */
  storeImage?: (name: string, img: PreparedImage, tile: [number, number]) => string;
}

const PENDING = 'asset:pending';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Is this a plan material of its own (not the plan's definition of a library or User Catalog material)? */
function ownMaterial(id: string): boolean {
  return id.startsWith('custom:') || id.startsWith('asset:');
}

/** The image data URL of an asset texture id in the open plan. */
export function assetDataUrl(app: App, textureId: string): string | null {
  return app.store.data.textures.find((t) => t.id === textureId)?.dataUrl ?? null;
}

/**
 * Edit a material in the Define Material dialog. Resolves the edited copy
 * on OK (an image chosen with Browse… is stored in the plan by then), or
 * null on Cancel. Nothing else is saved.
 */
export function defineMaterialDialog(app: App, draft: CustomMaterial, opts: DefineOptions = {}): Promise<CustomMaterial | null> {
  const d: CustomMaterial = JSON.parse(JSON.stringify(draft));
  let pending: PreparedImage | null = null;
  let pendingName = '';
  let retainAspect = true;
  let blendOn = !!d.tint && !(d.texture?.startsWith('asset:') && /^#f{6}$/i.test(d.tint));
  let colorTouched = !!draft.basedOn || !ownMaterial(draft.id) || draft.name !== 'New Material';
  // The plan's own definition of a library material (not a User Catalog entry being edited itself).
  const library = !opts.storeImage && !ownMaterial(d.id) && !!originalDef(d.id);
  let patRetain = true;

  const isAsset = (): boolean => !!d.texture?.startsWith('asset:');

  // PATTERN panel: the draft's own pattern, else the one its texture gives it.
  const currentPattern = (): MaterialPattern => materialPattern(customDef(d));
  const patCanvas = h('canvas', 'mat-def-patprev');
  patCanvas.width = 176;
  patCanvas.height = 176;
  patCanvas.setAttribute('role', 'img');
  patCanvas.setAttribute('aria-label', 'Pattern Preview');
  const norm360 = (a: number): number => ((a % 360) + 360) % 360;
  /** Keep Pattern/Texture in Sync: move the texture with the pattern (offset and angle changes). */
  const moveTexture = (dx: number, dy: number, da: number): void => {
    if (!d.patternSync || !d.texture) return;
    const off: [number, number] = [(d.offset?.[0] ?? 0) + dx, (d.offset?.[1] ?? 0) + dy];
    if (off[0] || off[1]) d.offset = off;
    else delete d.offset;
    const a = norm360((d.angle ?? 0) + da);
    if (a) d.angle = a;
    else delete d.angle;
  };
  /** Keep Pattern/Texture in Sync: move and scale the material's own pattern with the texture. */
  const followTexture = (kx: number, ky: number, dx: number, dy: number, da: number): void => {
    if (!d.patternSync || !d.pattern) return;
    const p = scalePattern(d.pattern, kx, ky);
    const off: [number, number] = [(p.offset?.[0] ?? 0) + dx, (p.offset?.[1] ?? 0) + dy];
    if (off[0] || off[1]) p.offset = off;
    else delete p.offset;
    const a = norm360((p.angle ?? 0) + da);
    if (a) p.angle = a;
    else delete p.angle;
    d.pattern = p;
  };
  /** Edit the pattern: from now on it is the material's own. */
  const editPattern = (fn: (p: MaterialPattern) => void, structural = false): void => {
    const p = currentPattern();
    fn(p);
    d.pattern = p;
    changed(structural);
  };
  const assetUrl = (tid: string): string | null => (tid === 'pending' ? (pending?.dataUrl ?? null) : (assetDataUrl(app, tid) ?? userImage(tid)));

  const preview = new MaterialPreview(app, assetUrl);
  const texBox = h('div', 'mat-def-texprev');
  const texCanvas = h('canvas');
  const texCap = h('div', 'muted mat-def-texcap');
  texBox.append(h('div', 'mat-def-texlabel', 'Texture Preview'), texCanvas, texCap);
  const side = h('div', 'mat-def-side');
  side.append(preview.element, texBox);

  let assetImg: HTMLImageElement | null = null;
  let assetImgSrc = '';
  const imageFor = (): HTMLImageElement | null => {
    if (!isAsset()) return null;
    const url = assetUrl(d.texture!.slice(6));
    if (!url) return null;
    if (url !== assetImgSrc) {
      assetImgSrc = url;
      assetImg = new Image();
      assetImg.onload = () => refreshPreview();
      assetImg.src = url;
    }
    return assetImg;
  };

  const refreshPreview = (): void => {
    const def = customDef(d, library ? originalDef(d.id) : undefined);
    const cls = MATERIAL_CLASSES.find((c) => c.id === (d.materialClass ?? 'general'))?.label ?? '';
    preview.show(def, `${d.name} · ${cls}`);
    const c = renderSwatch({ ...def, opacity: 1 }, 64, imageFor());
    texCanvas.width = c.width;
    texCanvas.height = c.height;
    texCanvas.getContext('2d')!.drawImage(c, 0, 0);
    texCap.textContent = def.texture && def.tile ? `One tile: ${formatLength(def.tile[0])} × ${formatLength(def.tile[1])}` : 'No Texture';
    drawPatternPreview(patCanvas, materialPattern(def), d.color);
  };

  let dlg: PaneledDialog;
  const changed = (structural = false): void => {
    refreshPreview();
    if (structural) dlg.refresh();
  };

  const setPattern = (v: string): void => {
    if (v === '') {
      delete d.texture;
      delete d.textureParams;
      delete d.tile;
      delete d.bump;
      delete d.offset;
      delete d.angle;
      if (!isAsset()) blendOn = false;
      delete d.tint;
    } else if (v !== d.texture) {
      const info = generatorInfo(v);
      if (isAsset()) delete d.tint;
      d.texture = v;
      if (info) {
        d.textureParams = { ...info.defaults };
        d.tile = [...info.tile];
        d.bump = info.bump;
        // Start from the pattern's own colours unless the user already chose some.
        if (!colorTouched && typeof info.defaults[info.primary] === 'string') d.color = String(info.defaults[info.primary]);
        if (info.accent && typeof info.defaults[info.accent] === 'string' && !d.accent) d.accent = String(info.defaults[info.accent]);
      }
      if (blendOn && !d.tint) d.tint = '#ffffff';
    }
    changed(true);
  };

  const useImage = (img: PreparedImage, name: string): void => {
    pending = img;
    pendingName = name;
    const aspect = img.height / img.width;
    d.texture = PENDING;
    delete d.textureParams;
    d.tile = [48, Math.round(48 * aspect * 100) / 100];
    d.imageColor = img.average;
    d.color = img.average;
    d.tint = blendOn ? (d.tint ?? '#ffffff') : '#ffffff';
    d.bump = d.bump ?? 0.3;
    if (d.name === 'New Material') d.name = name;
  };

  const browse = async (): Promise<void> => {
    const f = await app.files.open(IMAGE_FILTERS, true);
    if (!f?.data) return;
    let img: PreparedImage;
    try {
      img = await prepareImage(f.data, f.name);
    } catch {
      app.ui.toast("That file couldn't be read as an image.", 'error');
      return;
    }
    useImage(img, prettyName(f.name));
    changed(true);
  };
  if (opts.image) useImage(opts.image.prepared, opts.image.name);

  const fieldsGeneral = (): Field[] => {
    const g = d.texture && !isAsset() ? generatorInfo(d.texture) : undefined;
    const out: Field[] = [{ kind: 'text', label: 'Material Name', value: d.name, set: (v) => ((d.name = v.trim() || d.name), changed()) }];
    if (library) out.push({ kind: 'info', label: 'Library material', value: 'Changes apply to this plan only' });
    else out.push({ kind: 'text', label: `Folder in ${CUSTOM_CATEGORY}`, value: d.category ?? '', set: (v) => (d.category = v.trim() || undefined) });
    out.push({
      kind: 'color',
      label: g ? 'Material Color (pattern)' : 'Material Color',
      value: d.color,
      set: (v) => {
        d.color = v;
        colorTouched = true;
        changed();
      },
    });
    if (g?.accent) out.push({ kind: 'color', label: g.accentLabel ?? 'Accent Color', value: d.accent ?? d.color, set: (v) => ((d.accent = v), changed()) });
    if (d.basedOn && d.basedOn !== d.id) out.push({ kind: 'info', label: 'Copied from', value: originalDef(d.basedOn)?.name ?? d.basedOn });
    return out;
  };

  const fieldsSource = (): Field[] => {
    const patterns = [{ value: '', label: 'No Texture' }, ...generatorList().map((x) => ({ value: x.id, label: `Pattern: ${x.label}` }))];
    if (isAsset()) patterns.splice(1, 0, { value: d.texture!, label: `Image: ${pending && d.texture === PENDING ? pendingName : 'Imported image'}` });
    else if (d.texture && !generatorInfo(d.texture)) patterns.splice(1, 0, { value: d.texture, label: `Texture: ${d.texture}` });
    return [
      { kind: 'select', label: 'Texture', value: d.texture ?? '', options: patterns, set: (v) => setPattern(v) },
      { kind: 'button', label: 'Browse…', run: () => void browse() },
      ...(d.texture ? [{ kind: 'button' as const, label: 'Remove', run: () => setPattern('') }] : []),
    ];
  };

  const fieldsScale = (): Field[] => {
    if (!d.texture) return [];
    const tile = d.tile ?? [48, 48];
    const setSize = (axis: 0 | 1, v: number): void => {
      const t: [number, number] = [...(d.tile ?? tile)];
      const before: [number, number] = [...t];
      const k = v / Math.max(t[axis], 0.01);
      t[axis] = v;
      if (retainAspect) t[1 - axis] = Math.round(t[1 - axis] * k * 1000) / 1000;
      d.tile = t;
      followTexture(t[0] / before[0], t[1] / before[1], 0, 0, 0);
      changed(retainAspect || !!d.patternSync);
    };
    const out: Field[] = [
      { kind: 'length', label: 'Width (X Scale)', value: tile[0], min: 0.1, set: (v) => setSize(0, v) },
      { kind: 'length', label: 'Height (Y Scale)', value: tile[1], min: 0.1, set: (v) => setSize(1, v) },
      { kind: 'checkbox', label: 'Retain Aspect Ratio', value: retainAspect, set: (v) => (retainAspect = v) },
    ];
    const img = imageFor();
    const natural = isAsset() ? (img && img.naturalWidth ? img.naturalHeight / img.naturalWidth : pending ? pending.height / pending.width : null) : (() => {
      const g = generatorInfo(d.texture!);
      return g ? g.tile[1] / g.tile[0] : null;
    })();
    if (natural)
      out.push({
        kind: 'button',
        label: 'Reset Original Aspect Ratio',
        run: () => {
          const t = d.tile ?? tile;
          d.tile = [t[0], Math.round(t[0] * natural * 1000) / 1000];
          followTexture(1, d.tile[1] / t[1], 0, 0, 0);
          changed(true);
        },
      });
    return out;
  };

  const fieldsPlacement = (): Field[] => {
    if (!d.texture) return [];
    const off = d.offset ?? [0, 0];
    const sync = (): boolean => !!d.patternSync && !!d.pattern;
    return [
      {
        kind: 'length',
        label: 'X Position',
        value: off[0],
        set: (v) => {
          const o = d.offset ?? off;
          followTexture(1, 1, v - o[0], 0, 0);
          d.offset = [v, o[1]];
          changed(sync());
        },
      },
      {
        kind: 'length',
        label: 'Y Position',
        value: off[1],
        set: (v) => {
          const o = d.offset ?? off;
          followTexture(1, 1, 0, v - o[1], 0);
          d.offset = [o[0], v];
          changed(sync());
        },
      },
      {
        kind: 'angle',
        label: 'Angle',
        value: d.angle ?? 0,
        set: (v) => {
          const a = norm360(v);
          followTexture(1, 1, 0, 0, a - (d.angle ?? 0));
          d.angle = a || undefined;
          changed(sync());
        },
      },
    ];
  };

  const fieldsBlend = (): Field[] => {
    if (!d.texture) return [];
    const out: Field[] = [
      {
        kind: 'checkbox',
        label: 'Blend with Texture',
        value: blendOn,
        set: (v) => {
          blendOn = v;
          if (isAsset()) d.tint = v ? (d.tint ?? '#ffffff') : '#ffffff';
          else if (v) d.tint = d.tint ?? '#ffffff';
          else delete d.tint;
          changed(true);
        },
      },
    ];
    if (blendOn) out.push({ kind: 'color', label: 'Blend Color', value: d.tint ?? '#ffffff', set: (v) => ((d.tint = v), changed()) });
    out.push({
      kind: 'button',
      label: 'Set Material Color Using Texture',
      run: () => {
        if (isAsset()) {
          const img = imageFor();
          if (img && img.naturalWidth) d.color = averageColor(img);
          else if (d.imageColor) d.color = d.imageColor;
        } else {
          const c = textureCanvas(d.texture!, customDef(d).textureParams ?? {}, 64);
          if (c && !generatorInfo(d.texture!)) d.color = averageColor(c);
          else if (c) app.ui.toast('This pattern takes its colours from the Material Color.');
        }
        colorTouched = true;
        changed(true);
      },
    });
    return out;
  };

  const fieldsMaps = (): Field[] => {
    if (!d.texture) return [];
    return [{ kind: 'number', label: 'Bump Map Strength', value: d.bump ?? 0, min: 0, max: 3, step: 0.05, set: (v) => ((d.bump = v || undefined), changed()) }];
  };

  const fieldSync = (): Field => ({
    kind: 'checkbox',
    label: 'Keep Pattern/Texture in Sync',
    value: !!d.patternSync,
    set: (v) => {
      if (v) d.patternSync = true;
      else delete d.patternSync;
    },
  });

  const fieldsPatternColors = (): Field[] => {
    const p = currentPattern();
    return [
      {
        kind: 'color',
        label: 'Material Color',
        value: d.color,
        set: (v) => {
          d.color = v;
          colorTouched = true;
          changed();
        },
      },
      { kind: 'color', label: 'Line Color', value: p.lineColor ?? PATTERN_DEFAULTS.lineColor, set: (v) => editPattern((q) => (q.lineColor = v)) },
      { kind: 'number', label: 'Line Weight', value: p.lineWeight ?? PATTERN_DEFAULTS.lineWeight, min: 1, max: 20, step: 1, set: (v) => editPattern((q) => (q.lineWeight = v)) },
      {
        kind: 'number',
        label: 'Shading Contrast',
        unit: '%',
        value: p.shading ?? PATTERN_DEFAULTS.shading,
        min: 0,
        max: 100,
        step: 5,
        set: (v) => editPattern((q) => (q.shading = Math.max(0, Math.min(100, v)))),
      },
    ];
  };

  const fieldsPatternType = (): Field[] => [
    {
      kind: 'select',
      label: 'Type',
      value: currentPattern().type,
      options: PATTERN_TYPES.map((t) => ({ value: t.id, label: t.label })),
      set: (v) => {
        d.pattern = withPatternType(currentPattern(), v as PatternType);
        changed(true);
      },
    },
  ];

  const fieldsPatternScale = (): Field[] => {
    const p = currentPattern();
    const info = patternTypeInfo(p.type);
    const setSize = (axis: 0 | 1, v: number): void => {
      const q = currentPattern();
      const old: [number, number] = [q.width, info.height ? q.height : q.width];
      const now: [number, number] = [...old];
      now[axis] = v;
      if (patRetain && info.height) now[1 - axis] = Math.round(old[1 - axis] * (v / Math.max(old[axis], 1e-6)) * 1000) / 1000;
      if (!info.height) now[1] = now[0];
      q.width = now[0];
      q.height = now[1];
      d.pattern = q;
      // Keep Pattern/Texture in Sync: the texture scales by the same amount.
      if (d.patternSync && d.texture) {
        const t = d.tile ?? customDef(d).tile ?? [48, 48];
        const r = (x: number): number => Math.round(x * 1000) / 1000;
        d.tile = [r((t[0] * now[0]) / old[0]), r((t[1] * now[1]) / old[1])];
      }
      changed(true);
    };
    const out: Field[] = [{ kind: 'length', label: info.spacing ? 'Spacing' : 'Width', value: p.width, min: 0.05, set: (v) => setSize(0, v) }];
    if (info.height)
      out.push(
        { kind: 'length', label: 'Height', value: p.height, min: 0.05, set: (v) => setSize(1, v) },
        { kind: 'checkbox', label: 'Retain Aspect Ratio', value: patRetain, set: (v) => (patRetain = v) },
      );
    return out;
  };

  const fieldsPatternPlacement = (): Field[] => {
    const p = currentPattern();
    const info = patternTypeInfo(p.type);
    const off = p.offset ?? [0, 0];
    const out: Field[] = [];
    if (info.rowOffset)
      out.push({
        kind: 'number',
        label: 'Row Offset',
        unit: '%',
        value: Math.round((p.rowOffset ?? 0.5) * 1000) / 10,
        min: 0,
        max: 100,
        step: 5,
        set: (v) => editPattern((q) => (q.rowOffset = Math.max(0, Math.min(1, v / 100)))),
      });
    const setOffset = (axis: 0 | 1, v: number): void =>
      editPattern((q) => {
        const o: [number, number] = [...(q.offset ?? [0, 0])];
        moveTexture(axis === 0 ? v - o[0] : 0, axis === 1 ? v - o[1] : 0, 0);
        o[axis] = v;
        if (o[0] || o[1]) q.offset = o;
        else delete q.offset;
      }, !!d.patternSync);
    out.push(
      { kind: 'length', label: 'Horizontal Offset', value: off[0], set: (v) => setOffset(0, v) },
      { kind: 'length', label: 'Vertical Offset', value: off[1], set: (v) => setOffset(1, v) },
      {
        kind: 'angle',
        label: 'Angle',
        value: p.angle ?? 0,
        set: (v) =>
          editPattern((q) => {
            const a = norm360(v);
            moveTexture(0, 0, a - (q.angle ?? 0));
            if (a) q.angle = a;
            else delete q.angle;
          }, !!d.patternSync),
      },
    );
    return out;
  };

  const fieldsProps = (): Field[] => {
    const uses = classUses(d.materialClass);
    const out: Field[] = [
      {
        kind: 'select',
        label: 'Material Class',
        value: d.materialClass ?? 'general',
        options: MATERIAL_CLASSES.map((c) => ({ value: c.id, label: c.label })),
        set: (v) => {
          const c = v as MaterialClass;
          d.materialClass = c === 'general' ? undefined : c;
          if ((c === 'transparent' || c === 'water') && d.opacity > 0.8) d.opacity = c === 'water' ? 0.7 : 0.3;
          if (c === 'translucent' && d.opacity > 0.95) d.opacity = 0.75;
          if (c === 'plastic' && d.roughness > 0.6) d.roughness = 0.4;
          if (c === 'metal' && d.roughness > 0.6) d.roughness = 0.3;
          changed(true);
        },
      },
    ];
    if (uses.roughness) out.push({ kind: 'number', label: 'Roughness', value: d.roughness, min: 0, max: 1, step: 0.05, set: (v) => ((d.roughness = v), changed()) });
    if (uses.metalness) out.push({ kind: 'checkbox', label: 'Metallic', value: d.metalness >= 0.5, set: (v) => ((d.metalness = v ? 0.9 : 0), changed(true)) });
    if (uses.metalness && d.metalness > 0) out.push({ kind: 'number', label: 'Metalness', value: d.metalness, min: 0, max: 1, step: 0.05, set: (v) => ((d.metalness = v), changed()) });
    if (uses.opacity)
      out.push({
        kind: 'number',
        label: 'Transparency',
        unit: '%',
        value: Math.round((1 - d.opacity) * 100),
        min: 0,
        max: 98,
        step: 1,
        set: (v) => ((d.opacity = Math.max(0.02, Math.min(1, 1 - v / 100))), changed()),
      });
    if (uses.glow) {
      out.push({ kind: 'number', label: 'Emissive', value: d.glow ?? 0, min: 0, max: 5, step: 0.1, set: (v) => ((d.glow = v || undefined), changed(true)) });
      if ((d.glow ?? 0) > 0) out.push({ kind: 'color', label: 'Emissive Color', value: d.emissive ?? d.color, set: (v) => ((d.emissive = v), changed()) });
    }
    if (!uses.roughness && !uses.opacity && !uses.glow) out.push({ kind: 'info', label: 'Properties', value: 'Set by the Material Class' });
    return out;
  };

  const panels = (): PanelDef[] => [
    {
      name: 'General',
      render: opts.note ? (el) => el.append(h('p', 'mat-def-note', opts.note!)) : undefined,
      groups: [{ fields: fieldsGeneral() }],
    },
    {
      name: 'Pattern',
      groups: [
        { fields: [fieldSync()] },
        { title: 'Colors', fields: fieldsPatternColors() },
        { title: 'Pattern', fields: fieldsPatternType() },
        ...(currentPattern().type !== 'none'
          ? [
              { title: 'Scale', fields: fieldsPatternScale() },
              { title: 'Offset and Angle', fields: fieldsPatternPlacement() },
            ]
          : []),
        {
          title: 'Pattern Preview',
          fields: [
            {
              kind: 'custom' as const,
              render: (el: HTMLElement) => {
                el.classList.add('mat-def-patbox');
                el.append(patCanvas, h('div', 'muted mat-def-patcap', 'Pattern lines show in Vector Views (choose Vector View above the 3D preview).'));
              },
            },
          ],
        },
      ],
    },
    {
      name: 'Texture',
      groups: [
        ...(d.texture ? [{ fields: [fieldSync()] }] : []),
        { title: 'Texture Source', fields: fieldsSource() },
        ...(d.texture
          ? [
              { title: 'Scale', fields: fieldsScale() },
              { title: 'Offset and Angle', fields: fieldsPlacement() },
              { title: 'Material Color', fields: fieldsBlend() },
              { title: 'Material Maps', fields: fieldsMaps() },
            ]
          : []),
      ],
    },
    { name: 'Properties', groups: [{ title: 'Material Class and Properties', fields: fieldsProps() }] },
  ];

  return new Promise((resolve) => {
    let done = false;
    const finish = (r: CustomMaterial | null): void => {
      if (done) return;
      done = true;
      dlg.close();
      preview.dispose();
      resolve(r);
    };
    dlg = new PaneledDialog({
      title: opts.title ?? 'Define Material',
      key: 'materials.define',
      className: 'mat-def',
      panels,
      preview: side,
      width: 900,
      height: 600,
      numberStyle: false,
      onOk: () => {
        if (!d.name.trim()) d.name = 'Material';
        if (d.texture === PENDING && pending) {
          const tile = d.tile ?? [48, 48];
          d.texture = opts.storeImage ? `asset:${opts.storeImage(pendingName || d.name, pending, tile)}` : addTextureAsset(app, pendingName || d.name, pending, tile);
        }
        if (!d.texture?.startsWith('asset:')) delete d.imageColor;
        finish(d);
      },
      onCancel: () => finish(null),
    });
    // Chief: Add to Library at the bottom of Define Material [M p.1117].
    if (!opts.storeImage)
      dlg.frame.footerLeft.append(
      dialogButton(
        'Add to Library',
        () => {
          const img = d.texture === PENDING && pending ? { name: pendingName || d.name, dataUrl: pending.dataUrl, width: d.tile?.[0] ?? 48, height: d.tile?.[1] ?? 48 } : undefined;
          addToLibrary(app, d, img);
        },
        { title: 'Add this material to the User Catalog for use in other plans' },
      ),
    );
    refreshPreview();
    // The preview canvas has its size once the dialog is on screen.
    requestAnimationFrame(() => preview.render());
  });
}

/** File > Import > Import Texture as Material…: pick an image, then Define Material on a new material using it. */
export async function importTexture(app: App): Promise<string | null> {
  const f = await app.files.open(IMAGE_FILTERS, true);
  if (!f?.data) return null;
  return importTextureData(app, f.name, f.data);
}

/** Import image bytes as a new plan material (through the Define Material dialog). Resolves its id, or null. */
export async function importTextureData(app: App, fileName: string, data: ArrayBuffer): Promise<string | null> {
  let img: PreparedImage;
  try {
    img = await prepareImage(data, fileName);
  } catch {
    app.ui.toast("That file couldn't be read as an image.", 'error');
    return null;
  }
  const name = prettyName(fileName);
  const draft = blankDraft();
  draft.name = name;
  draft.category = 'Imported';
  draft.roughness = 0.8;
  return editAndSave(app, draft, { image: { prepared: img, name } });
}

/**
 * Define Material for a plan material and save it (one undo step).
 * Resolves the saved id, or null if cancelled.
 */
export async function editAndSave(app: App, draft: CustomMaterial, opts: DefineOptions = {}): Promise<string | null> {
  const out = await defineMaterialDialog(app, draft, opts);
  if (!out) return null;
  app.store.commit((plan) => putCustom(plan, out));
  return out.id;
}
