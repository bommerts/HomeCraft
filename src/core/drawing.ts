// The 2D display list. Every feature draws the plan by emitting primitives
// (polylines/polygons, arcs, text) in plan coordinates, each tagged with a
// layer and optionally the entity it belongs to. The same list is rendered
// to the screen canvas, hit-tested for selection, printed on layout sheets
// and written to DXF/SVG/PDF, so never draw plan content straight to a canvas.

import type { Vec2 } from './geometry';

/** Something selectable: an entity type registered with registerEntityType, and its id. */
export interface EntityRef {
  type: string;
  id: string;
}

export interface Stroke {
  color: string;
  /** Line width in screen pixels at any zoom (printed as width * 0.25 mm). Default 1. */
  width?: number;
  /** Dash pattern in screen pixels. */
  dash?: number[];
  /** Width in plan inches instead of pixels (scales with zoom). Overrides `width`. */
  planWidth?: number;
}

export interface Hatch {
  /** Distance between hatch lines in plan inches. */
  spacing: number;
  /** Degrees, counter-clockwise on screen from the +x axis. */
  angle: number;
  color: string;
  /** Add a second set of lines at angle + 90. */
  cross?: boolean;
}

interface PrimBase {
  layer: string;
  /** The entity this primitive belongs to; makes it clickable. */
  ref?: EntityRef;
  /** Hit-test priority: higher wins when several primitives are under the cursor. */
  pick?: number;
}

export interface PolyPrim extends PrimBase {
  k: 'poly';
  pts: Vec2[];
  closed?: boolean;
  fill?: string;
  hatch?: Hatch;
  stroke?: Stroke;
}

/** A circular arc (or full circle when a1 - a0 = 2π). Angles in radians in plan x/y. */
export interface ArcPrim extends PrimBase {
  k: 'arc';
  c: Vec2;
  r: number;
  a0: number;
  a1: number;
  /** Counter-clockwise in x/y algebra (which is clockwise on screen, since y is down). */
  ccw?: boolean;
  fill?: string;
  stroke?: Stroke;
}

export interface TextPrim extends PrimBase {
  k: 'text';
  at: Vec2;
  text: string;
  /** Cap height in plan inches (scales with zoom), e.g. 9 for room labels. */
  size: number;
  /** Fixed on-screen size in px instead of `size` (UI-like labels). */
  px?: number;
  color?: string;
  bold?: boolean;
  italic?: boolean;
  align?: 'left' | 'center' | 'right';
  baseline?: 'top' | 'middle' | 'bottom';
  /** Rotation in radians (plan x/y, so positive turns clockwise on screen). */
  angle?: number;
  /** Background box color drawn behind the text. */
  bg?: string;
}

/** A raster image placed in plan coordinates (e.g. an imported underlay). */
export interface ImagePrim extends PrimBase {
  k: 'image';
  /** URL (usually data:) of the image. */
  src: string;
  /** Top-left corner and size in plan inches. */
  at: Vec2;
  w: number;
  h: number;
  angle?: number;
  opacity?: number;
}

export type Prim = PolyPrim | ArcPrim | TextPrim | ImagePrim;

type Style = Omit<PolyPrim, 'k' | 'pts' | 'layer' | 'ref' | 'pick'>;

/**
 * Collects primitives. `layer`, `ref` and `pick` set the defaults for
 * everything emitted while they are in effect (see `with`).
 */
export class DrawingBuilder {
  prims: Prim[] = [];
  layer: string;
  ref: EntityRef | undefined;
  pick: number | undefined;

  constructor(layer = 'default') {
    this.layer = layer;
  }

  /** Emit everything inside `fn` on `layer`, optionally owned by `ref` with hit priority `pick`. */
  with(opts: { layer?: string; ref?: EntityRef | null; pick?: number }, fn: () => void): void {
    const saved = [this.layer, this.ref, this.pick] as const;
    if (opts.layer !== undefined) this.layer = opts.layer;
    if (opts.ref !== undefined) this.ref = opts.ref ?? undefined;
    if (opts.pick !== undefined) this.pick = opts.pick;
    try {
      fn();
    } finally {
      [this.layer, this.ref, this.pick] = saved;
    }
  }

  private base(): PrimBase {
    const b: PrimBase = { layer: this.layer };
    if (this.ref) b.ref = this.ref;
    if (this.pick !== undefined) b.pick = this.pick;
    return b;
  }

  add(p: Prim): void {
    this.prims.push(p);
  }

  poly(pts: Vec2[], style: Style = {}): void {
    if (pts.length < 2) return;
    this.prims.push({ ...this.base(), k: 'poly', pts, ...style });
  }

  line(a: Vec2, b: Vec2, stroke: Stroke): void {
    this.poly([a, b], { stroke });
  }

  /** Closed polygon. */
  polygon(pts: Vec2[], style: Omit<Style, 'closed'> = {}): void {
    this.poly(pts, { ...style, closed: true });
  }

  rect(x: number, y: number, w: number, h: number, style: Omit<Style, 'closed'> = {}): void {
    this.polygon(
      [
        { x, y },
        { x: x + w, y },
        { x: x + w, y: y + h },
        { x, y: y + h },
      ],
      style,
    );
  }

  arc(c: Vec2, r: number, a0: number, a1: number, style: { stroke?: Stroke; fill?: string; ccw?: boolean } = {}): void {
    this.prims.push({ ...this.base(), k: 'arc', c, r, a0, a1, ...style });
  }

  circle(c: Vec2, r: number, style: { stroke?: Stroke; fill?: string } = {}): void {
    this.arc(c, r, 0, Math.PI * 2, style);
  }

  text(at: Vec2, text: string, opts: Omit<TextPrim, 'k' | 'at' | 'text' | 'layer' | 'ref' | 'pick' | 'size'> & { size?: number } = {}): void {
    this.prims.push({ ...this.base(), k: 'text', at, text, size: opts.size ?? 9, ...opts });
  }

  image(src: string, at: Vec2, w: number, h: number, opts: { angle?: number; opacity?: number } = {}): void {
    this.prims.push({ ...this.base(), k: 'image', src, at, w, h, ...opts });
  }
}

/**
 * A local coordinate frame for drawing symbols (e.g. a library object):
 * maps local points to plan points by rotation then translation.
 */
export function frame(origin: Vec2, rotation: number, mirrored = false): (p: Vec2) => Vec2 {
  const c = Math.cos(rotation);
  const s = Math.sin(rotation);
  return (p: Vec2) => {
    const x = mirrored ? -p.x : p.x;
    return { x: origin.x + x * c - p.y * s, y: origin.y + x * s + p.y * c };
  };
}

/** Axis-aligned bounds of a list of primitives (text uses its anchor point). */
export function primBounds(prims: Prim[]): { minX: number; minY: number; maxX: number; maxY: number } | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const addPt = (x: number, y: number): void => {
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x);
    maxY = Math.max(maxY, y);
  };
  for (const p of prims) {
    if (p.k === 'poly') for (const q of p.pts) addPt(q.x, q.y);
    else if (p.k === 'arc') {
      addPt(p.c.x - p.r, p.c.y - p.r);
      addPt(p.c.x + p.r, p.c.y + p.r);
    } else if (p.k === 'text') addPt(p.at.x, p.at.y);
    else {
      addPt(p.at.x, p.at.y);
      addPt(p.at.x + p.w, p.at.y + p.h);
    }
  }
  return minX === Infinity ? null : { minX, minY, maxX, maxY };
}
