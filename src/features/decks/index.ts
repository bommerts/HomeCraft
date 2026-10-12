// Decks, porches and patios (Build > Railing and Deck): Deck Railing walls
// and the Deck / Porch rooms they enclose (rooms.ts, railwall.ts), the
// Polygon Shaped Deck and Porch tools (which make those rooms), the Patio
// Slab and older polygon decks (the 'deck' entity), plan symbols, 3D models
// with framing, railings and steps, walk-through surfaces, properties and the
// materials list.

import type { App } from '../../core/app';
import { add, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerFloorHoles,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerRoomType,
  registerSnapPoints,
  registerTool,
  registerToolGroup,
  roomTypes,
  type Handle,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import './materials';
import './railwall';
import './roomprops';
import { buildDeck, buildDeckRoom } from './build3d';
import { drawDecks } from './draw2d';
import { deckEstimate } from './estimate';
import { KIND_LABEL, decksOf, normalizeDeck, type Deck, type DeckKind } from './model';
import { dropStackedDeckTags, offsetOutline, platformsOn, typeDeckRooms } from './rooms';
import { deckSections } from './props';
import { deckTool, snapDeckPoint } from './tool';

export type { Deck, DeckKind } from './model';
export { platformsOn, railContext, type Platform } from './rooms';

registerLayer({ id: 'decks', name: 'Decks, Porches & Patios', group: 'Architectural', order: 14, has3d: true });
// Shared with the foundations feature (same definition; either may load first).
registerToolGroup({ id: 'foundation', label: 'Foundation & Decks', order: 40 });

// ---------------------------------------------------------------------------
// Data

const KINDS: DeckKind[] = ['deck', 'porch', 'patio'];

registerMigration((d) => {
  const raw = (d as { decks?: unknown }).decks;
  const list = Array.isArray(raw) ? (raw as Partial<Deck>[]) : [];
  d.decks = list
    .filter((x) => x && typeof x === 'object' && Array.isArray(x.pts))
    .map((x) => {
      const deck = {
        ...x,
        id: String(x.id ?? newId('dk')),
        levelId: String(x.levelId ?? ''),
        kind: KINDS.includes(x.kind as DeckKind) ? (x.kind as DeckKind) : 'deck',
        pts: x.pts!.map((p) => ({ x: Number(p?.x) || 0, y: Number(p?.y) || 0 })),
      } as Deck;
      if (!d.levels.some((l) => l.id === deck.levelId)) deck.levelId = (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
      return deck;
    });
});

// Plans saved with stacked Deck tags (a sliver made one on every edit) lose the extra copies.
registerMigration((d) => dropStackedDeckTags(d));

// A room enclosed by Deck Railing becomes a Deck room (unless it has a type).
registerNormalizer((d) => typeDeckRooms(d));

// The Deck room type, for plans and tests without the room-types feature (which replaces it).
if (!roomTypes.get('deck')) registerRoomType({ id: 'deck', label: 'Deck', order: 72, kind: 'exterior' });

registerNormalizer((d) => {
  if (!d.decks) return;
  const levels = new Set(d.levels.map((l) => l.id));
  d.decks = d.decks.filter((x) => levels.has(x.levelId));
  for (const x of d.decks) normalizeDeck(x);
  d.decks = d.decks.filter((x) => x.pts.length >= 3);
});

const findDeck = (d: PlanData, id: string): Deck | undefined => d.decks?.find((x) => x.id === id);
const deckOf = (app: App, id: string): Deck | undefined => findDeck(app.store.data, id);

// ---------------------------------------------------------------------------
// Entity

function overridesOf(d: PlanData, id: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) if (k.startsWith(`${id}:`)) out[k.slice(id.length + 1)] = m;
  return out;
}

const rot = (p: Vec2, about: Vec2, angle: number): Vec2 => {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

registerEntityType({
  id: 'deck',
  title: (app, id) => KIND_LABEL[deckOf(app, id)?.kind ?? 'deck'],
  exists: (app, id) => !!deckOf(app, id),
  levelOf: (app, id) => deckOf(app, id)?.levelId,
  remove(d, id) {
    if (d.decks) d.decks = d.decks.filter((x) => x.id !== id);
  },
  translate(d, id, delta) {
    const x = findDeck(d, id);
    if (x) x.pts = x.pts.map((p) => add(p, delta));
  },
  rotate(d, id, angle, about) {
    const x = findDeck(d, id);
    if (!x) return;
    x.pts = x.pts.map((p) => rot(p, about, angle));
    if (typeof x.boardAngle === 'number') x.boardAngle = ((((x.boardAngle + (angle * 180) / Math.PI) % 180) + 180) % 180);
  },
  copy(app, id) {
    const x = deckOf(app, id);
    return x ? { deck: clone(x), materials: overridesOf(app.store.data, id) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as { deck?: Deck; materials?: Record<string, string> };
    if (!src?.deck?.pts) return null;
    const deck: Deck = { ...clone(src.deck), id: newId('dk'), levelId, pts: src.deck.pts.map((p) => add(p, delta)) };
    (d.decks ??= []).push(deck);
    for (const [slot, m] of Object.entries(src.materials ?? {})) d.materials[`${deck.id}:${slot}`] = m;
    return deck.id;
  },
  handles(app, id): Handle[] {
    const deck = deckOf(app, id);
    if (!deck) return [];
    const n = deck.pts.length;
    const hs: Handle[] = deck.pts.map((p, i) => ({
      p: { ...p },
      kind: 'corner',
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(_p, e) {
          const x = findDeck(a.store.data, id);
          if (!x) return;
          // Grid, wall faces and corners (no angle snap: a corner keeps whole-inch positions).
          x.pts[i] = snapDeckPoint(a, e, null, [x.pts[i]]).point;
        },
      }),
    }));
    // Edge handles push one edge in or out, keeping its direction.
    for (let i = 0; i < n; i++) {
      const p = deck.pts[i];
      const q = deck.pts[(i + 1) % n];
      if (dist(p, q) < 12) continue;
      const nrm = perp(norm(sub(q, p)));
      hs.push({
        p: scale(add(p, q), 0.5),
        kind: 'edge',
        cursor: 'move',
        drag: (a: App, start: Vec2) => {
          const p0 = { ...p };
          const q0 = { ...q };
          const grid = Number(a.prefs.get('grid')) || 1;
          return {
            move(pt) {
              const x = findDeck(a.store.data, id);
              if (!x) return;
              const off = Math.round(dot(sub(pt, start), nrm) / grid) * grid;
              x.pts[i] = add(p0, scale(nrm, off));
              x.pts[(i + 1) % x.pts.length] = add(q0, scale(nrm, off));
            },
          };
        },
      });
    }
    return hs;
  },
  overlay(app, id, d) {
    const deck = deckOf(app, id);
    if (!deck) return;
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const color = '#2f7de1';
    const n = deck.pts.length;
    for (let i = 0; i < n; i++) {
      const a = deck.pts[i];
      const b = deck.pts[(i + 1) % n];
      if (dist(a, b) < 6) continue;
      // Outside the deck: the right of each edge of a counter-clockwise outline.
      const out = scale(perp(norm(sub(b, a))), -1);
      const off = 16 * px;
      const sa = add(a, scale(out, off));
      const sb = add(b, scale(out, off));
      d.line(sa, sb, { color });
      for (const s of [sa, sb]) d.line(add(s, scale(out, -4 * px)), add(s, scale(out, 4 * px)), { color });
      d.text(scale(add(sa, sb), 0.5), formatLength(dist(a, b)), { px: 11, bold: true, color, bg: 'rgba(255,255,255,0.92)' });
    }
  },
  open: (app) => app.ui.showPanel('properties'),
});

registerProps({ id: 'deck', type: 'deck', order: 0, sections: (app, ref) => deckSections(app, ref.id) });

// ---------------------------------------------------------------------------
// Tools, drawing, 3D, snapping, estimating

const ICON_DECK =
  '<svg viewBox="0 0 16 16"><rect x="1.5" y="3.5" width="13" height="9" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M1.5 6.5h13M1.5 9.5h13" stroke="currentColor" stroke-width="0.9"/></svg>';
const ICON_PORCH =
  '<svg viewBox="0 0 16 16"><path d="M1.5 2.5h13" stroke="currentColor" stroke-width="2"/><rect x="1.5" y="5.5" width="13" height="8" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M4 5.5v8M8 5.5v8M12 5.5v8" stroke="currentColor" stroke-width="0.8"/></svg>';
const ICON_PATIO =
  '<svg viewBox="0 0 16 16"><rect x="1.5" y="3.5" width="13" height="9" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M1.5 8h13M5.5 3.5V8M10.5 3.5V8M3.5 8v4.5M8 8v4.5M12.5 8v4.5" stroke="currentColor" stroke-width="0.8"/></svg>';

registerTool(deckTool('deck', 10, ICON_DECK));
registerTool(deckTool('porch', 11, ICON_PORCH));
registerTool(deckTool('patio', 12, ICON_PATIO));

registerDrawer({ id: 'decks', order: 15, draw: drawDecks });

registerBuilder3D({
  id: 'decks',
  order: 25,
  build(ctx) {
    for (const deck of decksOf(ctx.plan)) {
      try {
        buildDeck(ctx, deck);
      } catch (err) {
        console.error(`Deck ${deck.id} failed to build`, err);
      }
    }
    const levels = ctx.plan.levels;
    levels.forEach((level, i) => {
      // Posts don't go down through rooms on the floors below (a deck over the house).
      const below = levels.slice(0, i).filter((l) => l.kind === 'floor');
      const supported = (q: { x: number; y: number }): boolean => !below.some((l) => ctx.store.roomAt(l.id, q));
      for (const p of platformsOn(ctx.store, level.id)) {
        try {
          buildDeckRoom(ctx, p, supported);
        } catch (err) {
          console.error(`Deck room ${p.tagId} failed to build`, err);
        }
      }
    });
  },
});

// Deck and Porch rooms get a platform instead of the level's floor: cut the floor out
// (a hair inside the room, so the neighbouring rooms' floors are not touched).
registerFloorHoles({
  id: 'deck-rooms',
  holes: (app, level) => platformsOn(app.store, level.id).map((p) => offsetOutline(p.room.center, p.room.center.map(() => 0.1)).pts),
});

registerSnapPoints({
  id: 'decks',
  points: (app, levelId) => decksOf(app.store.data).filter((x) => x.levelId === levelId).flatMap((x) => x.pts),
});

registerEstimator({ id: 'decks', estimate: (app) => deckEstimate(app.store.data, app.store.data.levels.flatMap((l) => platformsOn(app.store, l.id))) });
