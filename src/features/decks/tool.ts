// The Deck / Porch / Patio tools: drag a rectangle, or click corners and
// close the shape (click the first corner, double-click, Enter or right-click).
// Points snap to wall faces and their corners (so a deck butts the house),
// to other decks' corners, and otherwise to 15° angles and the grid.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, dist, dot, lineIntersect, norm, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import type { PropSection, Tool, ToolPointer } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { formatArea, formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { attachedEdges, wallFaces } from './context';
import type { Seg } from './layout';
import { KIND_LABEL, decksOf, defaultMaterial, normalizeDeck, resolve, type Deck, type DeckKind, type DeckSteps } from './model';

const PREVIEW = '#2f7de1';
const SNAP_PX = 10;

export interface SnapHit {
  point: Vec2;
  kind: 'corner' | 'face' | 'grid';
}

const faceCache = { rev: -1, levelId: '', faces: [] as Seg[] };

function facesFor(app: App): Seg[] {
  if (faceCache.rev !== app.store.revision || faceCache.levelId !== app.levelId) {
    faceCache.rev = app.store.revision;
    faceCache.levelId = app.levelId;
    faceCache.faces = wallFaces(app.store.data, app.levelId);
  }
  return faceCache.faces;
}

const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/**
 * Snap a point for deck drawing: wall-face corners and deck corners, then a
 * wall face (where the 15° direction from `from` crosses it, or the nearest
 * whole grid step along it), else the editor's angle/grid snap.
 */
export function snapDeckPoint(app: App, e: ToolPointer, from: Vec2 | null, ignore: Vec2[] = []): SnapHit {
  const p = e.p;
  const tol = SNAP_PX / Math.max(app.editor.zoom, 0.01);
  const faces = facesFor(app);
  const ignored = (q: Vec2): boolean => ignore.some((i) => dist(i, q) < 0.01);
  let best: Vec2 | null = null;
  let bestD = tol;
  const consider = (q: Vec2): void => {
    const d = dist(p, q);
    if (d < bestD && !ignored(q)) {
      best = q;
      bestD = d;
    }
  };
  for (const f of faces) {
    consider(f.a);
    consider(f.b);
  }
  for (const deck of decksOf(app.store.data)) if (deck.levelId === app.levelId) for (const q of deck.pts) consider(q);
  if (best) return { point: r3(best), kind: 'corner' };
  const grid = Number(app.prefs.get('grid')) || 1;
  // The 15° direction from the last corner (computed here so the editor shows no stray snap mark).
  let angled: Vec2 | null = null;
  if (from && !e.shift && dist(p, from) > 1e-6) {
    const step = Math.PI / 12;
    const a = Math.round(Math.atan2(p.y - from.y, p.x - from.x) / step) * step;
    angled = { x: from.x + Math.cos(a) * dist(p, from), y: from.y + Math.sin(a) * dist(p, from) };
  }
  let face: { f: Seg; d: number; t: number } | null = null;
  for (const f of faces) {
    const c = closestOnSegment(p, f.a, f.b);
    if (c.d < tol && c.t > 0 && c.t < 1 && (!face || c.d < face.d)) face = { f, d: c.d, t: c.t };
  }
  if (face) {
    const { f } = face;
    const L = dist(f.a, f.b);
    const u = norm(sub(f.b, f.a));
    if (angled && from) {
      // Keep the 15° direction from the last corner and land exactly on the face.
      const dir = sub(angled, from);
      const hit = dir.x !== 0 || dir.y !== 0 ? lineIntersect(from, norm(dir), f.a, u) : null;
      if (hit && dist(hit, p) < tol * 2) {
        const t = dot(sub(hit, f.a), u);
        if (t >= -0.01 && t <= L + 0.01) return { point: r3(hit), kind: 'face' };
      }
    }
    const s = Math.max(0, Math.min(L, Math.round((face.t * L) / grid) * grid));
    return { point: r3(add(f.a, scale(u, s))), kind: 'face' };
  }
  return { point: e.snap({ from, free: e.shift, joints: false, walls: false }).point, kind: 'grid' };
}

/** Settings for new decks / porches / patios (per kind, for the session). */
interface NewDeckSettings {
  height: number | null;
  material: string | null;
  railing: boolean;
  steps: boolean;
}
const newSettings: Record<DeckKind, NewDeckSettings> = {
  deck: { height: null, material: null, railing: true, steps: true },
  porch: { height: null, material: null, railing: true, steps: true },
  patio: { height: null, material: null, railing: false, steps: false },
};

/** Steps on the open edge facing away from the house (or the longest edge), when the deck is high enough to need them. */
export function defaultSteps(app: App, deck: Deck): DeckSteps | null {
  if (deck.kind === 'patio') return null;
  const level = app.store.level(deck.levelId);
  const grade = gradeOf(app.store.data.settings);
  const r = resolve(deck, level?.elevation ?? 0, grade);
  const top = (level?.elevation ?? 0) + r.rel;
  if (top - grade < 4) return null;
  const n = deck.pts.length;
  const attached = attachedEdges(deck.pts, wallFaces(app.store.data, deck.levelId));
  const width = deck.kind === 'porch' ? 60 : 48;
  const houseMids = deck.pts.map((p, i) => scale(add(p, deck.pts[(i + 1) % n]), 0.5)).filter((_, i) => attached[i]);
  let best = -1;
  let bestScore = -Infinity;
  for (let i = 0; i < n; i++) {
    if (attached[i]) continue;
    const a = deck.pts[i];
    const b = deck.pts[(i + 1) % n];
    const L = dist(a, b);
    if (L < width + 6) continue;
    const mid = scale(add(a, b), 0.5);
    const score = houseMids.length ? Math.min(...houseMids.map((m) => dist(m, mid))) * 1000 + L : L;
    if (score > bestScore) {
      bestScore = score;
      best = i;
    }
  }
  return best >= 0 ? { edge: best, width, at: 0.5 } : null;
}

/** Create a deck of `kind` with outline `pts` on the current level; returns its id. */
export function createDeck(app: App, kind: DeckKind, pts: Vec2[]): string | null {
  const s = newSettings[kind];
  const deck: Deck = { id: newId('dk'), levelId: app.levelId, kind, pts: pts.map(r3) };
  if (s.height !== null) deck.height = s.height;
  if (s.material) deck.material = s.material;
  if (kind !== 'patio' && !s.railing) deck.railing = false;
  normalizeDeck(deck);
  if (deck.pts.length < 3 || Math.abs(polygonArea(deck.pts)) < 144 * 4) {
    app.ui.toast(`That ${KIND_LABEL[kind].toLowerCase()} is too small.`, 'error');
    return null;
  }
  deck.steps = s.steps ? defaultSteps(app, deck) : null;
  app.store.commit((d) => {
    (d.decks ??= []).push(deck);
  });
  return deck.id;
}

function idleProps(app: App, kind: DeckKind): PropSection[] {
  const s = newSettings[kind];
  const label = KIND_LABEL[kind];
  const level = app.level();
  const autoRel = resolve({ id: '', levelId: level.id, kind, pts: [] }, level.elevation, gradeOf(app.store.data.settings)).rel;
  const fields: PropSection['fields'] = [
    {
      kind: 'checkbox',
      label: kind === 'patio' ? 'At grade (automatic height)' : 'Automatic height',
      value: s.height === null,
      set: (v) => {
        s.height = v ? null : autoRel;
        app.ui.refreshPanels();
      },
    },
  ];
  if (s.height !== null) fields.push({ kind: 'length', label: 'Height from floor', value: s.height, min: -2400, max: 240, set: (v) => (s.height = v) });
  else fields.push({ kind: 'info', label: 'Height', value: `${formatLength(autoRel)} from the floor` });
  fields.push({ kind: 'material', label: kind === 'patio' ? 'Surface' : 'Decking', value: s.material ?? defaultMaterial(kind), set: (v) => (s.material = v) });
  if (kind !== 'patio') {
    fields.push({ kind: 'checkbox', label: 'Railing on open edges', value: s.railing, set: (v) => (s.railing = v) });
    fields.push({ kind: 'checkbox', label: 'Steps down to grade', value: s.steps, set: (v) => (s.steps = v) });
  }
  fields.push({ kind: 'info', label: 'Draw', value: 'Drag a rectangle, or click the corners' });
  return [{ title: `New ${label.toLowerCase()}s`, fields }];
}

/** Deck, Porch or Patio tool. */
export function deckTool(kind: DeckKind, order: number, icon: string): Tool {
  const st = {
    pts: [] as Vec2[],
    cursor: null as SnapHit | null,
    press: null as { p: Vec2; screen: Vec2 } | null,
    down: false,
    rect: false,
  };
  const label = KIND_LABEL[kind];
  const reset = (): void => {
    st.pts = [];
    st.press = null;
    st.rect = false;
    st.down = false;
  };
  const finish = (app: App): void => {
    const pts = st.pts;
    reset();
    if (pts.length < 3) return;
    const id = createDeck(app, kind, pts);
    if (id) app.select({ type: 'deck', id });
  };
  const rectPts = (a: Vec2, b: Vec2): Vec2[] => [a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }];
  return {
    id: kind,
    label,
    group: 'foundation',
    menu: 'Build/Decks',
    order,
    icon,
    hint: () =>
      st.rect
        ? 'Release at the opposite corner.'
        : st.pts.length
          ? 'Click the next corner (snaps to wall faces). Click the first corner, double-click, Enter or right-click to finish; Backspace removes a corner; Esc cancels. Shift: 45°/90° only; Ctrl: any angle.'
          : `Drag a rectangle for the ${label.toLowerCase()}, or click its corners. Edges against the house get no railing.`,
    deactivate: () => reset(),
    pointerDown(app, e) {
      if (e.button === 2) {
        if (st.pts.length >= 3) finish(app);
        else reset();
        return;
      }
      const last = st.pts[st.pts.length - 1] ?? null;
      const s = snapDeckPoint(app, e, last);
      st.cursor = s;
      st.down = true;
      if (!st.pts.length) {
        st.pts = [s.point];
        st.press = { p: s.point, screen: e.screen };
        return;
      }
      const tol = SNAP_PX / Math.max(app.editor.zoom, 0.01);
      if (st.pts.length >= 3 && dist(s.point, st.pts[0]) < tol) {
        finish(app);
        return;
      }
      if (last && dist(s.point, last) < 1) return;
      st.pts.push(s.point);
    },
    pointerMove(app, e) {
      const last = st.rect ? null : st.pts[st.pts.length - 1] ?? null;
      st.cursor = snapDeckPoint(app, e, last);
      if (st.down && st.press && st.pts.length === 1 && Math.hypot(e.screen.x - st.press.screen.x, e.screen.y - st.press.screen.y) > 6) st.rect = true;
    },
    pointerUp(app) {
      st.down = false;
      if (st.rect && st.press && st.cursor) {
        const a = st.press.p;
        const b = st.cursor.point;
        reset();
        if (Math.abs(b.x - a.x) < 24 || Math.abs(b.y - a.y) < 24) {
          app.ui.toast(`Drag a larger rectangle for the ${label.toLowerCase()}.`);
          return;
        }
        const id = createDeck(app, kind, rectPts(a, b));
        if (id) app.select({ type: 'deck', id });
        return;
      }
      st.press = null;
    },
    doubleClick(app) {
      if (st.pts.length >= 3) finish(app);
    },
    keyDown(app, e) {
      if (!st.pts.length) return false;
      if (e.key === 'Escape') {
        reset();
        return true;
      }
      if (e.key === 'Enter') {
        finish(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        st.pts.pop();
        if (!st.pts.length) reset();
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const c = st.cursor;
      if (c) drawSnapMark(app, d, c);
      if (!c || !st.pts.length) return;
      const pts = st.rect && st.press ? rectPts(st.press.p, c.point) : [...st.pts, c.point];
      if (pts.length >= 3) {
        d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: PREVIEW, width: 1.25 } });
        const area = Math.abs(polygonArea(pts));
        const mid = pts.reduce((m, q) => ({ x: m.x + q.x / pts.length, y: m.y + q.y / pts.length }), { x: 0, y: 0 });
        if (area > 144) d.text(mid, `${label} · ${formatArea(area)}`, { px: 11, color: PREVIEW, bold: true, bg: 'rgba(255,255,255,0.85)' });
      } else d.line(pts[0], pts[1], { color: PREVIEW, width: 1.25 });
      if (st.rect && st.press) {
        const r = rectPts(st.press.p, c.point);
        // Dimensions outside the rectangle (counter-clockwise order puts them outside).
        const ccw = polygonArea(r) > 0 ? r : [...r].reverse();
        lengthDimension(app, d, ccw[1], ccw[0], 0);
        lengthDimension(app, d, ccw[2], ccw[1], 0);
      } else {
        const a = st.pts[st.pts.length - 1];
        if (dist(a, c.point) >= 1) lengthDimension(app, d, a, c.point, 0);
      }
    },
    idleProps: (app) => idleProps(app, kind),
  };
}

function drawSnapMark(app: App, d: DrawingBuilder, s: SnapHit): void {
  if (s.kind === 'grid') return;
  const px = 1 / Math.max(app.editor.zoom, 0.01);
  const r = 5 * px;
  const p = s.point;
  const color = s.kind === 'corner' ? '#16a34a' : '#d97706';
  if (s.kind === 'corner') d.polygon([{ x: p.x - r, y: p.y - r }, { x: p.x + r, y: p.y - r }, { x: p.x + r, y: p.y + r }, { x: p.x - r, y: p.y + r }], { stroke: { color, width: 1.5 } });
  else {
    d.line({ x: p.x - r, y: p.y - r }, { x: p.x + r, y: p.y + r }, { color, width: 1.5 });
    d.line({ x: p.x + r, y: p.y - r }, { x: p.x - r, y: p.y + r }, { color, width: 1.5 });
  }
}

