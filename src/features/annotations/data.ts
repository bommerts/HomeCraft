// Plan data plumbing for dimensions and annotations: defaults (migration),
// consistency (normalizer: drop items on deleted floors, re-resolve
// associative dimension points, drop the extensions of a dimension string
// whose objects were deleted, drop labels whose target is gone), the
// Dimensioned Plan layer set, text styles, and small lookups shared by the
// modules.

import type { App } from '../../core/app';
import { registerWallEndSlideHook, type PlanData, type PlanSettings } from '../../core/model';
import { layers, registerMigration, registerNormalizer, type Field } from '../../core/registry';
import { unitSystem } from '../../core/units';
import { buildAnchorWorld, resolveAnchor, type AnchorWorld } from './anchors';
import { removeDimPoint } from './dimedit';
import {
  DEFAULT_DIM_STYLE,
  DEFAULT_FORMAT,
  DEFAULT_LOCATE,
  DEFAULT_NOTE_TYPES,
  DEFAULT_TEXT_STYLES,
  LAYER_OF,
  type Annotation,
  type AnnotationKind,
  type DimFormat,
  type Dimension,
  type DimStyle,
  type LocateSettings,
  type LocateTool,
  type NoteType,
  type TextNote,
  type TextStyle,
  type TextStyleProps,
} from './types';

/** A full-width explanatory note in a property panel or tool settings. */
export function hintField(text: string): Field {
  return {
    kind: 'custom',
    render(el) {
      el.classList.add('muted');
      el.style.fontSize = '12px';
      el.style.lineHeight = '1.35';
      el.textContent = text;
    },
  };
}

/** The plan's dimension defaults with every field filled. */
export function dimStyleOf(s: PlanSettings): DimStyle {
  const cur = (s.dimStyle ?? {}) as Partial<DimStyle>;
  const locate = {} as Record<LocateTool, LocateSettings>;
  for (const k of Object.keys(DEFAULT_LOCATE) as LocateTool[]) locate[k] = { ...DEFAULT_LOCATE[k], ...(cur.locate?.[k] ?? {}) };
  return {
    ...DEFAULT_DIM_STYLE,
    ...cur,
    locate,
    fmt: { ...DEFAULT_FORMAT, ...(cur.fmt ?? {}) },
    fmt2: { ...DEFAULT_DIM_STYLE.fmt2, ...(cur.fmt2 ?? {}) },
  };
}

/** A dimension's primary format (its own overrides on the defaults). */
export function dimFormatOf(style: DimStyle, dim?: Pick<Dimension, 'fmt'>): DimFormat {
  return { ...style.fmt, ...(dim?.fmt ?? {}) };
}

/** A dimension's secondary format, or null when it has none. */
export function dimFormat2Of(style: DimStyle, dim?: Pick<Dimension, 'fmt2'>): DimFormat | null {
  const f = { ...style.fmt2, ...(dim?.fmt2 ?? {}) };
  return f.on ? f : null;
}

// ---------------------------------------------------------------------------
// Text styles

export function textStylesOf(s: PlanSettings): TextStyle[] {
  return s.textStyles?.length ? s.textStyles : DEFAULT_TEXT_STYLES;
}

export function textStyleById(s: PlanSettings, id: string | undefined): TextStyle {
  const list = textStylesOf(s);
  return list.find((x) => x.id === (id ?? s.textDefaults?.style ?? 'default')) ?? list[0];
}

/** Character height of new text, callouts and markers: the default text style's. */
export function textSizeDefault(s: PlanSettings): number {
  return textStyleById(s, s.textDefaults?.style).size;
}

/** A text object's formatting: its text style with the object's own settings on top. */
export function resolvedTextStyle(s: PlanSettings, t: Pick<TextNote, 'style' | 'size' | 'bold' | 'italic' | 'underline' | 'color' | 'fill'>): TextStyleProps {
  const st = textStyleById(s, t.style);
  return {
    size: t.size ?? st.size,
    bold: t.bold ?? st.bold,
    italic: t.italic ?? st.italic,
    underline: t.underline ?? st.underline,
    color: t.color ?? st.color,
    fill: t.fill ?? st.fill,
  };
}

export function noteTypesOf(s: PlanSettings): NoteType[] {
  return s.noteTypes?.length ? s.noteTypes : DEFAULT_NOTE_TYPES;
}

/** The number each Note shows: its fixed number, else the next free one in placing order. */
export function noteNumbers(list: readonly Annotation[] | undefined): Map<string, number> {
  const out = new Map<string, number>();
  const notes = (list ?? []).filter((a): a is Extract<Annotation, { kind: 'note' }> => a.kind === 'note');
  const used = new Set(notes.flatMap((n) => (n.num ? [n.num] : [])));
  let next = 1;
  for (const n of notes) {
    if (n.num) {
      out.set(n.id, n.num);
      continue;
    }
    while (used.has(next)) next++;
    out.set(n.id, next);
    used.add(next);
  }
  return out;
}

// ---------------------------------------------------------------------------

export const findDim = (d: PlanData, id: string): Dimension | undefined => d.dimensions?.find((x) => x.id === id);
export const findAnno = (d: PlanData, id: string): Annotation | undefined => d.annotations?.find((x) => x.id === id);

export function annoOfKind<K extends AnnotationKind>(d: PlanData, id: string, kind: K): Extract<Annotation, { kind: K }> | undefined {
  const a = findAnno(d, id);
  return a && a.kind === kind ? (a as Extract<Annotation, { kind: K }>) : undefined;
}

/** The layer an annotation draws on. */
export function annoLayer(a: Annotation): string {
  return a.layer ?? LAYER_OF[a.kind];
}

/** The layer a dimension draws on. */
export function dimLayer(dim: Dimension, style?: DimStyle): string {
  return dim.layer ?? (dim.auto ? 'dimensions-auto' : style?.layer ?? 'dimensions');
}

/** Is a layer shown in the active layer set? */
export function layerShown(d: PlanData, layerId: string): boolean {
  const set = d.layerSets?.find((s) => s.id === d.activeLayerSet) ?? d.layerSets?.[0];
  const o = set?.overrides?.[layerId];
  if (o !== undefined) return o;
  return layers.get(layerId)?.visible ?? true;
}

/** All points of a dimension in anchor order: [a, ...mid, b] (+ c for angular). */
export function dimPoints(dim: Dimension): import('../../core/geometry').Vec2[] {
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  if (dim.kind === 'angular' && dim.c) pts.push(dim.c);
  return pts;
}

function setDimPoint(dim: Dimension, i: number, p: { x: number; y: number }): void {
  const n = 2 + (dim.mid?.length ?? 0);
  const q = { x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 };
  if (i === 0) dim.a = q;
  else if (i === n - 1) dim.b = q;
  else if (i < n - 1 && dim.mid) dim.mid[i - 1] = q;
  else if (i === n && dim.kind === 'angular') dim.c = q;
}

/** Points of a dimension with its anchors resolved against the model (falling back to the stored points). */
export function resolvedPoints(dim: Dimension, world: AnchorWorld | null): import('../../core/geometry').Vec2[] {
  const pts = dimPoints(dim);
  if (!world || !dim.anchors) return pts;
  return pts.map((p, i) => {
    const an = dim.anchors?.[i];
    return (an && resolveAnchor(world, an, p)) || p;
  });
}

/** Rounding step for dimension numbers in a format: its smallest fraction (or 1 mm, or its decimals). */
export function formatStep(app: App | null, f?: DimFormat): number {
  const units = !f || f.units === 'default' ? unitSystem() : f.units;
  if (units === 'mm' || units === 'cm' || units === 'm') {
    if (!f || f.units === 'default') return 1 / 25.4;
    const unitIn = units === 'mm' ? 1 / 25.4 : units === 'cm' ? 1 / 2.54 : 1 / 0.0254;
    return unitIn / Math.pow(10, Math.max(0, f.decimals));
  }
  if (units === 'ft') return 12 / Math.pow(10, Math.max(0, f?.decimals ?? 0));
  const frac = f && f.fraction > 0 ? f.fraction : Number(app?.prefs.get('fraction')) || 8;
  return 1 / frac;
}

/** Rounding step for dimension numbers: the display precision (1/fraction inch or 1 mm). */
export function roundingStep(app: App): number {
  return formatStep(app, dimStyleOf(app.store.data.settings).fmt);
}

// ---------------------------------------------------------------------------
// Anchor worlds, cached per store revision for drawing and tools.

let worldCache: { store: object; rev: number; map: Map<string, AnchorWorld> } | null = null;

export function anchorWorld(app: App, levelId: string): AnchorWorld {
  const rev = app.store.revision;
  if (!worldCache || worldCache.store !== app.store || worldCache.rev !== rev) worldCache = { store: app.store, rev, map: new Map() };
  let w = worldCache.map.get(levelId);
  if (!w) {
    w = buildAnchorWorld(app.store.data, levelId, app.store.outlines(levelId));
    worldCache.map.set(levelId, w);
  }
  return w;
}

// ---------------------------------------------------------------------------
// Migration and normalization

export const DIMENSIONED_SET = 'dimensioned';

registerMigration((d) => {
  if (!Array.isArray(d.dimensions)) d.dimensions = [];
  if (!Array.isArray(d.annotations)) d.annotations = [];
  d.settings.dimStyle = dimStyleOf(d.settings);
  d.settings.textDefaults = { size: 6, ...(d.settings.textDefaults ?? {}) };
  if (!Array.isArray(d.settings.textStyles) || !d.settings.textStyles.length) {
    // The plan's old single "text size" becomes the Default text style's size.
    d.settings.textStyles = DEFAULT_TEXT_STYLES.map((s) => (s.id === 'default' ? { ...s, size: d.settings.textDefaults?.size ?? s.size } : { ...s }));
  }
  if (!Array.isArray(d.settings.noteTypes) || !d.settings.noteTypes.length) d.settings.noteTypes = DEFAULT_NOTE_TYPES.map((t) => ({ ...t }));
  for (const dim of d.dimensions) {
    if (typeof dim.offset !== 'number' || !Number.isFinite(dim.offset)) dim.offset = 0;
    if (!dim.kind) dim.kind = 'aligned';
  }
  // A construction-drawing layer set: dimensions and notes on, room fills and furniture off.
  if (!d.layerSets.some((s) => s.id === DIMENSIONED_SET)) {
    d.layerSets.push({
      id: DIMENSIONED_SET,
      name: 'Dimensioned Plan',
      overrides: {
        dimensions: true,
        'dimensions-auto': true,
        text: true,
        annotations: true,
        cad: true,
        rooms: false,
        objects: false,
      },
    });
  }
});

registerNormalizer((d) => {
  const levels = new Set(d.levels.map((l) => l.id));
  if (d.dimensions?.length) {
    d.dimensions = d.dimensions.filter((x) => levels.has(x.levelId));
    const worlds = new Map<string, AnchorWorld>();
    const world = (levelId: string): AnchorWorld => {
      let w = worlds.get(levelId);
      if (!w) worlds.set(levelId, (w = buildAnchorWorld(d, levelId)));
      return w;
    };
    d.dimensions = d.dimensions.filter((dim) => {
      if (!dim.anchors) return true;
      const w = world(dim.levelId);
      let had = false;
      let live = false;
      const pts = dimPoints(dim);
      const dead: number[] = [];
      dim.anchors = dim.anchors.map((an, i) => {
        if (!an) return null;
        had = true;
        const p = resolveAnchor(w, an, pts[i]);
        if (!p) {
          dead.push(i);
          return null;
        }
        live = true;
        setDimPoint(dim, i, p);
        return an;
      });
      // A string loses the extensions of what was deleted (Chief); two points stay as they were.
      if (dim.kind !== 'angular') {
        for (const i of dead.sort((x, y) => y - x)) {
          if (dimPoints(dim).length <= 2) break;
          removeDimPoint(dim, i);
        }
      }
      if (!dim.anchors?.some(Boolean)) delete dim.anchors;
      // Automatic dimensions disappear with everything they located.
      return !(dim.auto && had && !live);
    });
  }
  if (d.annotations?.length) {
    const walls = new Set(d.walls.map((w) => w.id));
    const openings = new Set(d.openings.map((o) => o.id));
    const objects = new Set(d.objects.map((o) => o.id));
    const tags = new Set(d.roomTags.map((t) => t.id));
    const cad = new Set((d.cadShapes ?? []).map((s) => s.id));
    const dims = new Set((d.dimensions ?? []).map((s) => s.id));
    const exists: Record<string, Set<string>> = { wall: walls, opening: openings, object: objects, cad, dimension: dims };
    d.annotations = d.annotations.filter((a) => {
      if (a.kind !== 'north' && !levels.has(a.levelId)) return false;
      if (a.kind === 'label') {
        const set = exists[a.target.type];
        if (set && !set.has(a.target.id)) return false;
        if (a.target.type === 'room' && !a.target.id.startsWith('auto:') && !tags.has(a.target.id)) return false;
      }
      return true;
    });
  }
});

// A T stem's end a slid with the wall it tees into: points along it keep their place (they resolve from
// where they were), and their distance from end a keeps in step.
registerWallEndSlideHook((d, wallId, shift) => {
  for (const dim of d.dimensions ?? []) {
    for (const an of dim.anchors ?? []) if (an?.k === 'wpt' && an.w === wallId) an.s = Math.round((an.s + shift) * 1000) / 1000;
  }
});
