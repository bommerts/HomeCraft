// Composers for linked views: 3D views (a rendered picture or Plot Lines)
// and scaled elevation / section views (Plot Lines). Their content is made
// by linked.ts from the model and reaches the composer through the
// ComposeContext, so this stays pure. On screen, views whose model changed
// since they were made carry an "out of date" tag (never printed).

import type { ImageInfo } from './compose';
import { BLACK, type Rgba } from './color';
import type { El, Rect, Seg } from './elements';
import { CAPTION, MM, NOTICE, PT, rectEl, stroke, textEl } from './els';
import { textWidth } from './fonts';
import type { PlotLines } from './plotlines';

/** What the layout has for a linked view. */
export interface LinkedView {
  image?: ImageInfo;
  lines?: PlotLines;
  /** For Plot Lines of a 3D view: the view-plane point at the frame centre and the half height the frame shows. */
  view?: { cx: number; cy: number; halfH: number };
  /** The model changed since the view was made. */
  stale: boolean;
  /** Being made now. */
  pending: boolean;
}

/** Plot Lines line weights (paper inches). */
export const PLOT = {
  edge: 0.18 * MM,
  cut: 0.5 * MM,
  grade: 0.35 * MM,
};

/** Plot Lines as paper elements through a view-plane -> frame mapping. */
export function plotLineElements(lines: PlotLines, map: (x: number, y: number) => { x: number; y: number }, color: Rgba = BLACK): El[] {
  const out: El[] = [];
  const path = (f: Float32Array, width: number, dash?: number[]): void => {
    if (f.length < 4) return;
    const segs: Seg[] = [];
    for (let i = 0; i + 3 < f.length; i += 4) {
      const a = map(f[i], f[i + 1]);
      const b = map(f[i + 2], f[i + 3]);
      segs.push({ k: 'M', x: a.x, y: a.y }, { k: 'L', x: b.x, y: b.y });
    }
    out.push({ t: 'path', segs, stroke: { ...stroke(color, width, dash), cap: 'round' } });
  };
  path(lines.below, PLOT.edge, [0.06, 0.04]);
  path(lines.segs, PLOT.edge);
  path(lines.cut, PLOT.cut);
  if (lines.grade) {
    const [y, x0, x1] = lines.grade;
    const a = map(x0, y);
    const b = map(x1, y);
    out.push({
      t: 'path',
      segs: [
        { k: 'M', x: a.x, y: a.y },
        { k: 'L', x: b.x, y: b.y },
      ],
      stroke: stroke(color, PLOT.grade),
    });
  }
  return out;
}

/** Screen-only tags in the frame's top-right corner: out of date / updating. */
export function staleTag(out: El[], frame: Rect, link: LinkedView | null): void {
  if (!link || (!link.stale && !link.pending)) return;
  const text = link.pending ? 'Updating…' : 'Out of date';
  const size = Math.min(8 * PT, frame.h / 8);
  const w = textWidth(text, size, true) + size * 1.2;
  const h = size * 1.7;
  const x = frame.x + frame.w - w - size * 0.4;
  const y = frame.y + size * 0.4;
  out.push(rectEl({ x, y, w, h }, { fill: { r: 255, g: 246, b: 224, a: 0.95 }, stroke: stroke(NOTICE, 0.25 * MM) }));
  out.push(textEl(x + w / 2, y + h / 2 + size * 0.36, text, size, { bold: true, align: 'center', color: NOTICE }));
}

/** Placeholder while a view is first made (screen only). */
export function pendingPlaceholder(out: El[], frame: Rect, text: string): void {
  out.push(rectEl(frame, { fill: { r: 246, g: 244, b: 239, a: 1 } }));
  out.push(textEl(frame.w / 2, frame.h / 2, text, Math.min(10 * PT, frame.w / 30), { align: 'center', color: CAPTION }));
}
