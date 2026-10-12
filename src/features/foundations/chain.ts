// A chain-drawing tool for special wall kinds (Foundation Wall, Deck
// Railing), drawn like Chief's wall tools: click each corner or click and
// drag one wall at a time, type a length and press Enter, double-click,
// right-click or Esc to finish; Shift restricts to 45°/90°, Ctrl frees the
// angle. Every wall is one undoable step and joins / splits the walls it
// meets (addWallPieces).

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, norm, perp, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import { addWallPieces, type Wall } from '../../core/model';
import type { PropSection, Tool } from '../../core/registry';
import { parseLength } from '../../core/units';
import { drawSnap, lengthDimension } from '../walls/index';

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
const DRAG_PX = 6;

export function chainWallTool(o: ChainToolOptions): Tool {
  const st = {
    start: null as Vec2 | null,
    last: null as Vec2 | null,
    snap: null as Vec2 | null,
    typed: '',
    drawn: 0,
    press: null as { screen: Vec2 } | null,
  };
  let subscribed = false;
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
  const finish = (app: App): void => {
    st.start = null;
    st.last = null;
    st.typed = '';
    st.drawn = 0;
    showTyped(app);
  };
  const place = (app: App, pt: Vec2): void => {
    if (!st.last) {
      st.start = pt;
      st.last = pt;
      st.drawn = 0;
      return;
    }
    if (dist(pt, st.last) < 1) return;
    const from = st.last;
    const t = o.thickness(app);
    const h = o.height(app);
    const extra = o.extra(app);
    let ids: string[] = [];
    app.store.commit((d) => {
      ids = addWallPieces(d, app.levelId, from, pt, t, h, extra).map((w) => w.id);
    });
    o.added?.(app, ids);
    st.drawn += 1;
    st.typed = '';
    showTyped(app);
    if (st.start && samePoint(pt, st.start)) finish(app);
    else st.last = pt;
  };
  return {
    id: o.id,
    label: o.label,
    group: o.group,
    menu: o.menu,
    order: o.order,
    icon: o.icon,
    description: o.description,
    hint: () =>
      st.last
        ? 'Release (or click) at the next corner, or type a length and press Enter. Double-click, right-click or Esc finishes. Shift: 45°/90° only; Ctrl: any angle.'
        : `Click and drag to draw ${o.noun} (or click each corner). Shift: 45°/90° only; Ctrl: any angle.`,
    activate(app) {
      if (subscribed) return;
      subscribed = true;
      // Undo (or any edit) can remove the wall the chain ends on: end the chain then.
      app.store.onChange(() => {
        const last = st.last;
        if (app.tool !== o.id || !last || st.drawn === 0) return;
        if (!app.store.wallsOn(app.levelId).some((w) => samePoint(w.a, last) || samePoint(w.b, last))) finish(app);
      });
    },
    deactivate: (app) => finish(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        finish(app);
        return;
      }
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      place(app, s.point);
      st.snap = s.point;
      st.press = { screen: e.screen };
    },
    pointerMove(_app, e) {
      st.snap = e.snap({ from: st.last, ...drawSnap(e) }).point;
    },
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!press || !st.last || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) <= DRAG_PX) return;
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      const before = st.drawn;
      place(app, s.point);
      if (st.drawn > before) finish(app);
    },
    doubleClick: (app) => finish(app),
    keyDown(app, e) {
      if (!st.last) return false;
      if (e.ctrlKey || e.metaKey || e.altKey) return false;
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        if (st.typed) {
          st.typed = st.typed.slice(0, -1);
          showTyped(app);
        }
        return true;
      }
      if (e.key === 'Enter') {
        const L = parseLength(st.typed);
        st.typed = '';
        showTyped(app);
        if (L === null || L <= 0) return true;
        let dir = norm(sub(st.snap ?? app.editor.mouse, st.last));
        if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
        place(app, add(st.last, scale(dir, L)));
        return true;
      }
      if (e.key === 'Escape') {
        finish(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = st.last;
      const b = st.snap;
      if (!a || !b || dist(a, b) < 0.5) return;
      const t = o.thickness(app);
      if (o.preview) o.preview(app, d, a, b, t);
      else {
        const n = scale(perp(norm(sub(b, a))), t / 2);
        d.polygon([add(a, n), add(b, n), sub(b, n), sub(a, n)], { fill: 'rgba(47,125,225,0.35)', stroke: { color: PREVIEW, width: 1 } });
      }
      lengthDimension(app, d, a, b, t);
    },
    idleProps: o.idleProps,
  };
}
