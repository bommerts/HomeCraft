// A chain-drawing tool for special wall kinds (Foundation Wall, Deck
// Railing), drawn exactly like Chief's wall tools (features/walls/chain.ts):
// click and drag one wall at a time, click a wall to select it, right-drag,
// Alt+drag or Alt+click to draw continuously, type a length and press Enter
// or press Tab for Enter Coordinates; Shift restricts to 45°/90°, Ctrl frees
// the angle. Every wall is one undoable step and joins the walls it meets
// (addWallPieces: a wall it tees into stays whole, one it crosses is split).

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { Wall } from '../../core/model';
import type { PropSection } from '../../core/registry';
import { wallChain, type DrawingTool } from '../walls/chain';

export interface ChainToolOptions {
  id: string;
  label: string;
  group: string;
  menu: string;
  order: number;
  icon: string;
  description?: string;
  /** "a foundation wall", for the hint. */
  noun: string;
  thickness(app: App): number;
  height(app: App): number;
  /** Fields every new wall gets (its kind...). */
  extra(app: App): Partial<Wall>;
  /** Draw the wall being drawn (default: a translucent band). */
  preview?(app: App, d: DrawingBuilder, a: Vec2, b: Vec2, thickness: number): void;
  idleProps?(app: App): PropSection[] | null;
  /** Called after each wall is added (inside no commit), with the new walls' ids. */
  added?(app: App, ids: string[]): void;
}

const PREVIEW = '#2f7de1';

export function chainWallTool(o: ChainToolOptions): DrawingTool {
  return {
    id: o.id,
    label: o.label,
    group: o.group,
    menu: o.menu,
    order: o.order,
    icon: o.icon,
    description: o.description,
    ...wallChain({
      id: o.id,
      noun: o.noun,
      sizes: (app) => ({ thickness: o.thickness(app), height: o.height(app) }),
      extra: (app) => o.extra(app),
      added: (app, ids) => o.added?.(app, ids),
      preview(app, d, a, b, t) {
        if (o.preview) o.preview(app, d, a, b, t);
        else {
          const n = scale(perp(norm(sub(b, a))), t / 2);
          d.polygon([add(a, n), add(b, n), sub(b, n), sub(a, n)], { fill: 'rgba(47,125,225,0.35)', stroke: { color: PREVIEW, width: 1 } });
        }
      },
    }),
    idleProps: o.idleProps,
  };
}
