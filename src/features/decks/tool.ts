// The Polygon Shaped Deck, Porch and Patio Slab tools: drag a rectangle, or
// click corners and close the shape (foundations/polytool.ts). Points snap to
// wall faces and their corners (so a deck butts the house), to other decks'
// corners, and otherwise to 15° angles and the grid. Decks and porches become
// rooms bounded by Deck Railing (roomtool.ts); a patio is a slab entity.

import type { App } from '../../core/app';
import { polygonArea, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import type { PropSection, Tool, ToolPointer } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { formatLength } from '../../core/units';
import { polygonTool, r3, snapPlanPoint, type SnapHit } from '../foundations/polytool';
import { attachedEdges, wallFaces } from './context';
import { KIND_LABEL, decksOf, defaultMaterial, normalizeDeck, resolve, type Deck, type DeckKind, type DeckRoomSettings, type DeckSteps } from './model';
import { addDeckRoom, stepsEdge, type NewDeckRoom } from './roomtool';

export type { SnapHit } from '../foundations/polytool';

/** Snap a deck corner: wall faces and their corners, other decks' corners, else angle and grid. */
export function snapDeckPoint(app: App, e: ToolPointer, from: Vec2 | null, ignore: Vec2[] = []): SnapHit {
  const corners = decksOf(app.store.data)
    .filter((x) => x.levelId === app.levelId)
    .flatMap((x) => x.pts);
  return snapPlanPoint(app, e, from, ignore, corners);
}

/** Settings for new decks / porches / patios (per kind, for the session). */
interface NewDeckSettings {
  height: number | null;
  material: string | null;
  /** Railings on the open edges (decks and porches): automatic (guards above 30"; porches open below), all, or none. */
  edges: 'auto' | 'railing' | 'open';
  steps: boolean;
}
const newSettings: Record<DeckKind, NewDeckSettings> = {
  deck: { height: null, material: null, edges: 'railing', steps: true },
  porch: { height: null, material: null, edges: 'auto', steps: true },
  patio: { height: null, material: null, edges: 'open', steps: false },
};

/** Steps on the open edge facing away from the house (or the longest edge), when the deck is high enough to need them. */
export function defaultSteps(app: App, deck: Deck): DeckSteps | null {
  if (deck.kind === 'patio') return null;
  const level = app.store.level(deck.levelId);
  const grade = gradeOf(app.store.data.settings);
  const r = resolve(deck, level?.elevation ?? 0, grade);
  const top = (level?.elevation ?? 0) + r.rel;
  if (top - grade < 4) return null;
  const attached = attachedEdges(deck.pts, wallFaces(app.store.data, deck.levelId));
  const width = deck.kind === 'porch' ? 60 : 48;
  const best = stepsEdge(deck.pts, attached, width - 2 * 3.5 - 6);
  return best !== null ? { edge: best, width, at: 0.5 } : null;
}

/** Create a patio (a polygon slab) with outline `pts` on the current level; returns its id. */
export function createDeck(app: App, kind: DeckKind, pts: Vec2[]): string | null {
  const s = newSettings[kind];
  const deck: Deck = { id: newId('dk'), levelId: app.levelId, kind, pts: pts.map(r3) };
  if (s.height !== null) deck.height = s.height;
  if (s.material) deck.material = s.material;
  if (kind !== 'patio' && s.edges === 'open') deck.railing = false;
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

/**
 * Create a Deck or Porch room bounded by Deck Railing (one undo step);
 * returns its tag id, or null (with a message) when no room closes.
 */
export function createDeckRoom(app: App, kind: 'deck' | 'porch', pts: Vec2[], o: NewDeckRoom = {}, before?: { levelId: string; edit: (d: PlanData) => void }): string | null {
  const label = KIND_LABEL[kind].toLowerCase();
  if (pts.length < 3 || Math.abs(polygonArea(pts)) < 144 * 4) {
    app.ui.toast(`That ${label} is too small.`, 'error');
    return null;
  }
  const s = newSettings[kind];
  const opts: NewDeckRoom = { height: s.height, material: s.material, edges: s.edges, steps: s.steps, ...o };
  const levelId = before?.levelId ?? app.levelId;
  let tagId: string | null = null;
  app.store.beginTransaction();
  try {
    app.store.commit((d) => {
      before?.edit(d);
      tagId = addDeckRoom(d, levelId, kind, pts.map(r3), opts);
    });
  } catch (err) {
    app.store.rollbackTransaction();
    throw err;
  }
  if (!tagId || !app.store.rooms(levelId).some((r) => r.tag?.id === tagId)) {
    app.store.rollbackTransaction();
    app.ui.toast(`The ${label} could not be enclosed: draw it against the house walls or as a closed shape.`, 'error');
    return null;
  }
  app.store.commitTransaction();
  // A porch is covered by the automatic roof; with automatic roofs off, say how to get one.
  if (kind === 'porch' && app.store.data.settings.autoRoof !== true) app.ui.toast('Porch added. Automatic roofs are off: use Build > Roof > Build Roof to cover it.');
  return tagId;
}

/**
 * Replace a polygon deck or porch (plan.decks, from older plans) with a Deck
 * or Porch room bounded by Deck Railing, keeping its height, planking,
 * framing and railing settings. One undo step; returns the room's tag id.
 */
export function convertDeckToRoom(app: App, id: string): string | null {
  const deck = app.store.data.decks?.find((x) => x.id === id);
  if (!deck || deck.kind === 'patio') return null;
  const settings: DeckRoomSettings = {};
  for (const k of [
    'boardWidth',
    'boardGap',
    'boardAngle',
    'overhang',
    'joistSize',
    'joistSpacing',
    'beams',
    'beamSpacing',
    'posts',
    'postSpacing',
    'footings',
    'skirt',
    'borderPlanks',
    'noBorderAgainstWalls',
    'maxPlankLength',
    'beamSize',
    'beamPlies',
    'beamPosition',
    'beamEdgeOffset',
    'postSize',
  ] as const) {
    if (deck[k] !== undefined) (settings as Record<string, unknown>)[k] = deck[k];
  }
  const kind = deck.kind;
  return createDeckRoom(
    app,
    kind,
    deck.pts,
    {
      height: typeof deck.height === 'number' ? deck.height : null,
      material: deck.material ?? (kind === 'deck' ? 'decking-composite-brown' : 'decking-composite-gray'),
      edges: deck.railing === false ? 'open' : 'railing',
      steps: !!deck.steps,
      style: deck.railingStyle,
      railHeight: deck.railingHeight,
      settings,
    },
    {
      levelId: deck.levelId,
      edit: (d) => {
        d.decks = (d.decks ?? []).filter((x) => x.id !== id);
        for (const k of Object.keys(d.materials)) if (k.startsWith(`${id}:`)) delete d.materials[k];
      },
    },
  );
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
  fields.push({
    kind: 'material',
    label: kind === 'patio' ? 'Surface' : kind === 'porch' ? 'Porch floor' : 'Planking',
    value: s.material ?? (kind === 'porch' ? 'concrete-broom' : kind === 'deck' ? 'decking-cedar' : defaultMaterial(kind)),
    set: (v) => (s.material = v),
  });
  if (kind !== 'patio') {
    fields.push({
      kind: 'select',
      label: 'Open edges',
      value: s.edges,
      options: [
        { value: 'auto', label: 'Railing where above 30"' },
        { value: 'railing', label: 'Deck railing' },
        { value: 'open', label: 'No railing (deck edge)' },
      ],
      set: (v) => (s.edges = v as NewDeckSettings['edges']),
    });
    fields.push({ kind: 'checkbox', label: 'Steps down to grade', value: s.steps, set: (v) => (s.steps = v) });
    fields.push({
      kind: 'info',
      label: 'Creates',
      value: kind === 'porch' ? 'A Porch room: Deck Railing with posts to a beam, a ceiling and the roof over it.' : 'A Deck room bounded by Deck Railing, with planking, framing and supports.',
    });
  }
  fields.push({ kind: 'info', label: 'Draw', value: 'Drag a rectangle, or click the corners' });
  return [{ title: `New ${label.toLowerCase()}s`, fields }];
}

/** Deck, Porch or Patio tool. */
export function deckTool(kind: DeckKind, order: number, icon: string): Tool {
  const label = KIND_LABEL[kind];
  return polygonTool({
    id: kind,
    label,
    group: 'foundation',
    menu: 'Build/Decks',
    order,
    icon,
    noun: label,
    idleHint:
      kind === 'patio'
        ? 'Drag a rectangle for the patio slab, or click its corners.'
        : `Drag a rectangle for the ${label.toLowerCase()}, or click its corners: it becomes a ${label} room bounded by Deck Railing. Edges against the house get no railing.`,
    corners: (app) =>
      decksOf(app.store.data)
        .filter((x) => x.levelId === app.levelId)
        .flatMap((x) => x.pts),
    create(app, pts) {
      if (kind === 'patio') {
        const id = createDeck(app, kind, pts);
        if (id) app.select({ type: 'deck', id });
        return;
      }
      const id = createDeckRoom(app, kind, pts);
      if (id) app.select({ type: 'room', id });
    },
    idleProps: (app) => idleProps(app, kind),
  });
}
