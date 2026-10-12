// The chain-drawing wall tool shared by every straight wall tool (exterior,
// interior, foundation, pony, glass, half-wall, room divider): click each
// corner or click-and-drag one wall at a time, type a length, or press Tab
// (or Enter with nothing typed) for Chief's Enter Coordinates dialog.

import type { App } from '../../core/app';
import { add, dist, norm, perp, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import { addWallPieces, type Wall } from '../../core/model';
import type { Field, PropSection, Tool } from '../../core/registry';
import { parseLength } from '../../core/units';
import { DRAG_PX, drawSnap, kindOptions, lengthDimension, minWallLength, PREVIEW, wallHeight, wallThickness, type NewWallSettings } from './common';
import { enterCoordinates } from './coords';

export interface ChainToolOptions {
  id: string;
  label: string;
  key?: string;
  order: number;
  /** Wall kind drawn (null: the kind chosen in the tool's settings). */
  kind: string | null;
  settings: NewWallSettings;
  icon: string;
  menu: string;
  description?: string;
  /** "a wall", "a pony wall"... for the status bar. */
  noun?: string;
  /** Extra data for every wall drawn (pony preset, rail style, wall type...). */
  extra?: (app: App) => Partial<Wall>;
  /** Title of the tool's settings section (shown while nothing is selected). */
  propsTitle?: string;
  /** More settings for the tool's section. */
  moreFields?: (app: App) => Field[];
  /** Preview as a dashed line (invisible walls). */
  dashed?: boolean;
  /** Defaults that come from the plan (e.g. Foundation Defaults) instead of the kind, until a value is typed for the tool. */
  defaults?: (app: App) => { thickness?: number; height?: number };
  /** Names of the tool's Thickness and Height settings (e.g. a slab footing's Width and Depth). */
  sizeLabels?: { thickness: string; height: string };
}

/** Thickness and height the tool draws with: typed for the tool, else its plan defaults, else the kind's / floor's. */
export function toolSizes(app: App, kind: string, set: NewWallSettings, defaults?: (app: App) => { thickness?: number; height?: number }): { thickness: number; height: number } {
  const def = defaults?.(app) ?? {};
  return {
    thickness: set.thickness ?? def.thickness ?? wallThickness(app, kind, set),
    height: set.height ?? def.height ?? wallHeight(app, kind, set),
  };
}

/** Settings fields of a wall tool (its idle properties). */
export function newWallFields(
  app: App,
  kindFixed: string | null,
  set: NewWallSettings,
  title: string,
  more: Field[] = [],
  defaults?: (app: App) => { thickness?: number; height?: number },
  labels: { thickness: string; height: string } = { thickness: 'Thickness', height: 'Height' },
): PropSection[] {
  const kind = kindFixed ?? set.kind;
  const sizes = toolSizes(app, kind, set, defaults);
  const fields: Field[] = [];
  fields.push({
    kind: 'length',
    label: labels.thickness,
    value: sizes.thickness,
    min: 0.5,
    set: (t) => {
      set.thickness = t;
    },
  });
  fields.push({
    kind: 'length',
    label: labels.height,
    value: sizes.height,
    // A footing's depth can be shallow; a wall is at least 6" high.
    min: labels.height === 'Height' ? 6 : 1,
    set: (h) => {
      set.height = h;
    },
  });
  if (!kindFixed) {
    fields.push({
      kind: 'select',
      label: 'Kind',
      value: set.kind,
      options: kindOptions(),
      set: (k) => {
        set.kind = k;
        // A different kind starts from its own defaults.
        set.thickness = null;
        set.height = null;
        app.ui.refreshPanels();
      },
    });
  }
  fields.push(...more);
  fields.push({
    kind: 'button',
    label: 'Use plan defaults',
    run: () => {
      set.thickness = null;
      set.height = null;
      app.ui.refreshPanels();
    },
  });
  return [{ title, fields }];
}

/** Chain-drawing tool (walls, interior walls, room dividers and the other straight wall tools). */
export function chainTool(opts: ChainToolOptions): Tool {
  const st = {
    chainStart: null as Vec2 | null,
    last: null as Vec2 | null,
    snap: null as Vec2 | null,
    typed: '',
    /** Walls drawn in the current chain. */
    drawn: 0,
    /** The press of a possible click-and-drag. */
    press: null as { screen: Vec2 } | null,
    /** The Enter Coordinates dialog is open. */
    asking: false,
  };
  let subscribed = false;
  const kindOf = (): string => opts.kind ?? opts.settings.kind;
  const noun = opts.noun ?? (opts.settings.interior ? 'an interior wall' : 'a wall');
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
  const finish = (app: App): void => {
    st.chainStart = null;
    st.last = null;
    st.typed = '';
    st.drawn = 0;
    st.press = null;
    showTyped(app);
    app.editor.updateStatus();
  };
  const placePoint = (app: App, pt: Vec2): void => {
    if (!st.last) {
      st.chainStart = pt;
      st.last = pt;
      st.drawn = 0;
      return;
    }
    const from = st.last;
    const kind = kindOf();
    const { thickness: t, height: h } = toolSizes(app, kind, opts.settings, opts.defaults);
    // A wall shorter than this is two clicks at the same spot, never a wall (Chief).
    if (dist(pt, from) < minWallLength(app, t)) return;
    const extra: Partial<Wall> = { ...(kind === 'wall' ? {} : { kind }), ...(opts.extra?.(app) ?? {}) };
    app.store.commit((d) => addWallPieces(d, app.levelId, from, pt, t, h, extra));
    st.drawn += 1;
    st.typed = '';
    showTyped(app);
    if (st.chainStart && samePoint(pt, st.chainStart)) finish(app);
    else st.last = pt;
  };
  /** Tab / Enter while drawing: Chief's Enter Coordinates dialog for the wall's end. */
  const askCoordinates = (app: App): void => {
    const from = st.last;
    if (!from || st.asking) return;
    st.asking = true;
    st.press = null;
    const current = st.snap && dist(st.snap, from) > 0.5 ? st.snap : add(from, v(120, 0));
    void enterCoordinates(app, from, current).then((end) => {
      st.asking = false;
      if (!end || app.tool !== opts.id || !st.last || !samePoint(st.last, from)) return;
      placePoint(app, end);
      st.snap = st.last ? { ...end } : null;
      app.editor.requestDraw();
    });
  };
  return {
    id: opts.id,
    label: opts.label,
    group: 'walls',
    menu: opts.menu,
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    description: opts.description,
    hint: () =>
      st.last
        ? `Release (or click) at the next corner, type a length (e.g. 12'6 or 3.2m) and press Enter, or press Tab to enter coordinates. Double-click, right-click or Esc finishes. Shift: 45°/90° only; Ctrl: any angle.`
        : `Click and drag to draw ${noun} (or click each corner). Shift: 45°/90° only; Ctrl: any angle.`,
    activate(app) {
      if (subscribed) return;
      subscribed = true;
      // Undo/redo (or any other edit) can remove the wall the chain ends on:
      // end the chain instead of continuing from a corner that no longer exists.
      app.store.onChange(() => {
        const last = st.last;
        if (app.tool !== opts.id || !last || st.drawn === 0) return;
        if (!app.store.wallsOn(app.levelId).some((w) => samePoint(w.a, last) || samePoint(w.b, last))) finish(app);
      });
    },
    deactivate: (app) => finish(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        finish(app);
        return;
      }
      // A second click on the corner just placed (a pixel or two away) ends the chain
      // like a double-click instead of making a stub wall.
      if (st.last) {
        const s = app.editor.planToScreen(st.last);
        if (Math.hypot(s.x - e.screen.x, s.y - e.screen.y) < 4) {
          finish(app);
          return;
        }
      }
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      placePoint(app, s.point);
      st.snap = s.point;
      st.press = { screen: e.screen };
    },
    pointerMove(_app, e) {
      st.snap = e.snap({ from: st.last, ...drawSnap(e) }).point;
    },
    // Chief: click and drag a wall to its length; releasing creates it [M p.195, p.374].
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!press || !st.last || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) <= DRAG_PX) return; // a click: keep clicking corners
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      const before = st.drawn;
      placePoint(app, s.point);
      // One drag draws one wall; the next drag (from its end, which snaps) draws the next.
      if (st.drawn > before) finish(app);
    },
    doubleClick: (app) => finish(app),
    keyDown(app, e) {
      if (!st.last) return false;
      if (e.ctrlKey || e.metaKey || e.altKey) return false;
      if (e.key === 'Tab') {
        e.preventDefault();
        askCoordinates(app);
        return true;
      }
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        // Swallowed while drawing so an extra press never deletes anything else.
        if (st.typed) {
          st.typed = st.typed.slice(0, -1);
          showTyped(app);
        }
        return true;
      }
      if (e.key === 'Enter') {
        if (!st.typed.trim()) {
          // Chief: Enter (or Tab) while drawing opens Enter Coordinates.
          askCoordinates(app);
          return true;
        }
        const L = parseLength(st.typed);
        if (L === null || L <= 0) {
          st.typed = '';
          showTyped(app);
          return true;
        }
        const target = st.snap ?? app.editor.mouse;
        let dir = norm(sub(target, st.last));
        if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
        placePoint(app, add(st.last, scale(dir, L)));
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
      const kind = kindOf();
      const t = toolSizes(app, kind, opts.settings, opts.defaults).thickness;
      const n = perp(norm(sub(b, a)));
      if (opts.dashed || kind === 'divider') d.line(a, b, { color: PREVIEW, width: 1.5, dash: [6, 4] });
      else {
        const h = t / 2;
        d.polygon([add(a, scale(n, h)), add(b, scale(n, h)), sub(b, scale(n, h)), sub(a, scale(n, h))], {
          fill: 'rgba(47,125,225,0.35)',
          stroke: { color: PREVIEW, width: 1 },
        });
      }
      lengthDimension(app, d, a, b, t);
    },
    idleProps: (app) =>
      newWallFields(
        app,
        opts.kind,
        opts.settings,
        opts.propsTitle ?? (opts.kind === 'divider' ? 'New room dividers' : opts.settings.interior ? 'New interior walls' : 'New walls'),
        opts.moreFields?.(app) ?? [],
        opts.defaults,
        opts.sizeLabels,
      ),
  };
}
