// Room Specification > Deck and Deck Support (Chief [M p.470-473]) for Deck
// rooms and first-floor Porch rooms: planking (material, height, overhang,
// width, gap, direction), joists, beams, posts, footings and skirt. A porch
// can be a concrete slab or framed with planking.

import type { App } from '../../core/app';
import { ensureRoomTag, type PlanData, type RoomTag } from '../../core/model';
import { registerProps, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { JOIST_DEPTH, type DeckRoomSettings, type JoistSize } from './model';
import { autoPlatformHeight, isSlabMaterial, platformOfRoom, platformMaterial } from './rooms';

function editDeck(app: App, roomId: string, fn: (s: DeckRoomSettings, tag: RoomTag, d: PlanData) => void): void {
  const room = app.store.room(roomId);
  if (!room) return;
  app.store.commit((d) => {
    const tag = ensureRoomTag(d, room);
    const s: DeckRoomSettings = { ...(tag.deck ?? {}) };
    fn(s, tag, d);
    for (const k of Object.keys(s) as (keyof DeckRoomSettings)[]) if (s[k] === undefined) delete s[k];
    if (Object.keys(s).length) tag.deck = s;
    else delete tag.deck;
  });
}

const round2 = (x: number): number => Math.round(x * 100) / 100;

export function deckRoomSections(app: App, roomId: string): PropSection[] | null {
  const room = app.store.room(roomId);
  if (!room?.tag) return null;
  const p = platformOfRoom(app.store, room);
  if (!p) return null;
  const { r, layout } = p;
  const tagId = room.tag.id;
  const floorKey = `${tagId}:floor`;
  const set = (fn: (s: DeckRoomSettings) => void): void => editDeck(app, room.id, (s) => fn(s));
  const porch = p.kind === 'porch';
  const deck: Field[] = [];
  if (porch) {
    deck.push({
      kind: 'select',
      label: 'Porch floor',
      value: p.slab ? 'slab' : 'framed',
      options: [
        { value: 'slab', label: 'Concrete slab' },
        { value: 'framed', label: 'Framed, with deck planking' },
      ],
      set: (v) =>
        app.store.commit((d) => {
          const cur = platformMaterial(d, tagId, 'porch');
          if (v === 'slab' && !isSlabMaterial(cur)) d.materials[floorKey] = 'concrete-broom';
          if (v === 'framed' && isSlabMaterial(cur)) d.materials[floorKey] = 'decking-composite-gray';
        }),
    });
  }
  deck.push(
    {
      kind: 'material',
      label: p.slab ? 'Slab finish' : 'Planking',
      value: r.material,
      set: (m) =>
        app.store.commit((d) => {
          if (m) d.materials[floorKey] = m;
          else delete d.materials[floorKey];
        }),
    },
    {
      kind: 'checkbox',
      label: 'Automatic height',
      value: r.heightAuto,
      set: (v) => set((s) => (s.height = v ? undefined : r.rel)),
    },
    { kind: 'length', label: porch ? 'Porch floor height (from Floor)' : 'Deck height (from Floor)', value: r.rel, min: -2400, max: 600, set: (v) => set((s) => (s.height = v)) },
    { kind: 'info', label: 'Above grade', value: formatLength(p.top - p.grade) },
  );
  if (r.heightAuto) deck.push({ kind: 'info', label: 'Automatic', value: `${formatLength(-autoPlatformHeight(p.kind))} below the floor` });
  const sections: PropSection[] = [{ title: porch ? 'Porch' : 'Deck', order: 4, panel: 'Deck', fields: deck }];
  if (p.slab) return sections;

  // Deck Planking (Chief: overhang, max plank length, gap, direction, border planks).
  const planking: Field[] = [
    { kind: 'length', label: 'Plank overhang', value: r.overhang, min: 0, max: 12, set: (v) => set((s) => (s.overhang = v)) },
    { kind: 'length', label: 'Plank width', value: r.boardWidth, min: 1, max: 24, set: (v) => set((s) => (s.boardWidth = v)) },
    { kind: 'length', label: 'Plank gap width', value: r.boardGap, min: 0, max: 2, set: (v) => set((s) => (s.boardGap = v)) },
    {
      kind: 'checkbox',
      label: 'Max plank length',
      value: r.maxPlankLength !== null,
      set: (v) => set((s) => (s.maxPlankLength = v ? 192 : undefined)),
    },
  ];
  if (r.maxPlankLength !== null) planking.push({ kind: 'length', label: 'Longest plank', value: r.maxPlankLength, min: 24, max: 480, set: (v) => set((s) => (s.maxPlankLength = v)) });
  planking.push(
    {
      kind: 'checkbox',
      label: 'Automatic plank direction (along the house)',
      value: r.boardAngleAuto && typeof room.tag.deck?.boardAngle !== 'number',
      set: (v) => set((s) => (s.boardAngle = v ? undefined : round2((Math.atan2(layout.u.y, layout.u.x) * 180) / Math.PI))),
    },
    {
      kind: 'angle',
      label: 'Plank direction',
      value: round2((Math.atan2(layout.u.y, layout.u.x) * 180) / Math.PI),
      set: (v) => set((s) => (s.boardAngle = ((v % 180) + 180) % 180)),
    },
    { kind: 'number', label: 'Number of border planks', value: r.borderPlanks, min: 0, max: 4, step: 1, set: (v) => set((s) => (s.borderPlanks = Math.round(v) || undefined)) },
  );
  if (r.borderPlanks > 0)
    planking.push({ kind: 'checkbox', label: 'No border against walls', value: r.noBorderAgainstWalls, set: (v) => set((s) => (s.noBorderAgainstWalls = v ? undefined : false)) });
  planking.push({ kind: 'info', label: 'Planks', value: `${layout.boards.length + layout.borders.length} (${formatLength(layout.boardLength)} total)` });
  sections.push({ title: 'Deck Planking', order: 4.1, panel: 'Deck', fields: planking });

  const joists: Field[] = [
    {
      kind: 'select',
      label: 'Joist size',
      value: r.joistSize,
      options: (Object.keys(JOIST_DEPTH) as JoistSize[]).map((k) => ({ value: k, label: k })),
      set: (v) => set((s) => (s.joistSize = v as JoistSize)),
    },
    {
      kind: 'select',
      label: 'Spacing',
      value: String(r.joistSpacing),
      options: [12, 16, 19.2, 24]
        .map((n) => ({ value: String(n), label: `${n}" o.c.` }))
        .concat([12, 16, 19.2, 24].includes(r.joistSpacing) ? [] : [{ value: String(r.joistSpacing), label: `${r.joistSpacing}" o.c.` }]),
      set: (v) => set((s) => (s.joistSpacing = Number(v))),
    },
  ];
  sections.push({ title: 'Deck Joists', order: 4.2, panel: 'Deck', fields: joists });
  const ledger = layout.ledgers.reduce((s, q) => s + Math.hypot(q.b.x - q.a.x, q.b.y - q.a.y), 0);
  sections.push({
    title: 'Ledger Board',
    order: 4.3,
    panel: 'Deck',
    fields: [{ kind: 'info', label: 'Ledger board', value: ledger ? `${r.joistSize} treated, ${formatLength(ledger)} along the house` : 'None (free-standing deck)' }],
  });

  // Deck Support: beams and posts (Chief [M p.472]).
  const beams: Field[] = [{ kind: 'checkbox', label: 'Deck beams', value: r.beams, set: (v) => set((s) => (s.beams = v ? undefined : false)) }];
  if (r.beams) {
    beams.push(
      {
        kind: 'select',
        label: 'Depth',
        value: r.beamSize,
        options: (Object.keys(JOIST_DEPTH) as JoistSize[]).map((k) => ({ value: k, label: `${k} (${formatLength(JOIST_DEPTH[k])})` })),
        set: (v) => set((s) => (s.beamSize = v === '2x10' ? undefined : (v as JoistSize))),
      },
      { kind: 'number', label: 'Ply count', value: r.beamPlies, min: 1, max: 4, step: 1, set: (v) => set((s) => (s.beamPlies = Math.round(v) === 2 ? undefined : Math.round(v))) },
      { kind: 'info', label: 'Total width', value: formatLength(r.beamWidth) },
      {
        kind: 'select',
        label: 'Position',
        value: r.beamPosition,
        options: [
          { value: 'under', label: 'Under joists' },
          { value: 'with', label: 'With joists' },
        ],
        set: (v) => set((s) => (s.beamPosition = v === 'with' ? 'with' : undefined)),
      },
      { kind: 'length', label: 'Max spacing', value: r.beamSpacing, min: 24, max: 240, set: (v) => set((s) => (s.beamSpacing = v)) },
      { kind: 'length', label: 'Offset from deck edge', value: r.beamEdgeOffset, min: 0, max: 48, set: (v) => set((s) => (s.beamEdgeOffset = v)) },
    );
    if (r.beamPosition === 'under' && Math.abs(layout.beamTop - layout.joistTop) < 0.01)
      beams.push({ kind: 'info', label: 'Note', value: 'Too low for beams under the joists: they sit level with them.' });
  }
  sections.push({ title: 'Deck Beams', order: 5, panel: 'Deck Support', fields: beams });
  const posts: Field[] = [{ kind: 'checkbox', label: 'Deck posts', value: r.posts, set: (v) => set((s) => (s.posts = v ? undefined : false)) }];
  if (r.posts) {
    posts.push(
      {
        kind: 'select',
        label: 'Size',
        value: r.postSize,
        options: [
          { value: '4x4', label: '4x4' },
          { value: '6x6', label: '6x6' },
        ],
        set: (v) => set((s) => (s.postSize = v === '4x4' ? '4x4' : undefined)),
      },
      { kind: 'length', label: 'Max spacing', value: r.postSpacing, min: 24, max: 240, set: (v) => set((s) => (s.postSpacing = v)) },
    );
  }
  posts.push(
    { kind: 'checkbox', label: 'Deck post footings', value: r.footings, set: (v) => set((s) => (s.footings = v ? undefined : false)) },
    { kind: 'checkbox', label: 'Skirt (boards down to grade)', value: r.skirt, set: (v) => set((s) => (s.skirt = v === porch ? undefined : v)) },
    { kind: 'info', label: 'Framing', value: `${layout.joists.length} joists, ${layout.beams.length} beams, ${layout.posts.length} posts, ${layout.footings.length} footings` },
  );
  sections.push({ title: 'Deck Posts', order: 5.1, panel: 'Deck Support', fields: posts });
  return sections;
}

registerProps({ id: 'deck-room', type: 'room', order: 4, sections: (app, ref) => deckRoomSections(app, ref.id) });
