// Properties of a deck / porch / patio: kind and height, decking or paving,
// framing, railing and steps.

import type { App } from '../../core/app';
import { dist, norm, sub } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import type { Field, PropSection } from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { deckContext } from './context';
import {
  JOIST_DEPTH,
  KIND_LABEL,
  RAILING_LABEL,
  deckArea,
  deckPerimeter,
  defaultMaterial,
  normalizeDeck,
  type Deck,
  type DeckKind,
  type JoistSize,
  type RailingStyle,
} from './model';
import { convertDeckToRoom, defaultSteps } from './tool';

const findDeck = (d: PlanData, id: string): Deck | undefined => d.decks?.find((x) => x.id === id);

export const PAVING: { value: string; label: string }[] = [
  { value: 'concrete-broom', label: 'Concrete (broom finish)' },
  { value: 'concrete-stamped', label: 'Stamped concrete' },
  { value: 'pavers-brick', label: 'Brick pavers' },
  { value: 'pavers-gray', label: 'Gray pavers' },
  { value: 'flagstone', label: 'Flagstone' },
];

/** Which side of the deck an edge faces, for labels ("front", "left"...). */
function edgeSide(deck: Deck, i: number): string {
  const a = deck.pts[i];
  const b = deck.pts[(i + 1) % deck.pts.length];
  const d = norm(sub(b, a));
  // Counter-clockwise outline: outward is the right-hand normal.
  const out = { x: d.y, y: -d.x };
  const ang = (Math.atan2(out.y, out.x) * 180) / Math.PI;
  const names = ['right', 'bottom right', 'bottom', 'bottom left', 'left', 'top left', 'top', 'top right'];
  return names[((Math.round(ang / 45) % 8) + 8) % 8];
}

export function deckSections(app: App, id: string): PropSection[] | null {
  const deck = app.store.data.decks?.find((x) => x.id === id);
  if (!deck) return null;
  const { r, layout } = deckContext(app.store, deck);
  const edit = (fn: (x: Deck) => void): void =>
    app.store.commit((d) => {
      const x = findDeck(d, id);
      if (!x) return;
      fn(x);
      normalizeDeck(x);
    });
  const label = KIND_LABEL[deck.kind];
  const above = layout.top - layout.grade;

  const general: Field[] = [
    {
      kind: 'select',
      label: 'Kind',
      value: deck.kind,
      options: (['deck', 'porch', 'patio'] as DeckKind[]).map((k) => ({ value: k, label: KIND_LABEL[k] })),
      set: (v) =>
        edit((x) => {
          const was = x.kind;
          x.kind = v as DeckKind;
          // The surface follows the kind unless it was chosen by hand.
          if (x.material === defaultMaterial(was) || (was === 'patio') !== (x.kind === 'patio')) delete x.material;
          delete x.height;
          if (x.kind === 'patio') x.steps = null;
        }),
    },
    {
      kind: 'checkbox',
      label: deck.kind === 'patio' ? 'At grade (automatic height)' : 'Automatic height',
      value: r.heightAuto,
      set: (v) => edit((x) => (v ? delete x.height : (x.height = r.rel))),
    },
    { kind: 'length', label: 'Height from floor', value: r.rel, min: -2400, max: 600, set: (v) => edit((x) => (x.height = v)) },
    { kind: 'info', label: 'Above grade', value: formatLength(above) },
    { kind: 'info', label: 'Area', value: formatArea(deckArea(deck)) },
    { kind: 'info', label: 'Perimeter', value: formatLength(deckPerimeter(deck)) },
  ];
  const sections: PropSection[] = [{ title: label, order: 0, fields: general }];

  if (deck.kind === 'patio') {
    sections.push({
      title: 'Paving',
      order: 1,
      fields: [
        {
          kind: 'select',
          label: 'Surface',
          value: PAVING.some((p) => p.value === r.material) ? r.material : '',
          options: [...PAVING, ...(PAVING.some((p) => p.value === r.material) ? [] : [{ value: '', label: 'Custom material' }])],
          set: (v) => v && edit((x) => (x.material = v)),
        },
        { kind: 'material', label: 'Material', value: r.material, set: (v) => edit((x) => (v ? (x.material = v) : delete x.material)) },
        { kind: 'length', label: 'Thickness', value: r.thickness, min: 1, max: 24, set: (v) => edit((x) => (x.thickness = v)) },
      ],
    });
  } else {
    sections.push({
      title: 'Decking',
      order: 1,
      fields: [
        { kind: 'material', label: 'Decking', value: r.material, set: (v) => edit((x) => (v ? (x.material = v) : delete x.material)) },
        {
          kind: 'checkbox',
          label: 'Boards run along the house',
          value: r.boardAngleAuto,
          set: (v) =>
            edit((x) => {
              if (v) delete x.boardAngle;
              else x.boardAngle = Math.round(((Math.atan2(layout.u.y, layout.u.x) * 180) / Math.PI) * 100) / 100;
            }),
        },
        {
          kind: 'angle',
          label: 'Board direction',
          value: Math.round(((Math.atan2(layout.u.y, layout.u.x) * 180) / Math.PI) * 100) / 100,
          set: (v) => edit((x) => (x.boardAngle = ((v % 180) + 180) % 180)),
        },
        { kind: 'length', label: 'Board width', value: r.boardWidth, min: 1, max: 24, set: (v) => edit((x) => (x.boardWidth = v)) },
        { kind: 'length', label: 'Gap', value: r.boardGap, min: 0, max: 2, set: (v) => edit((x) => (x.boardGap = v)) },
        { kind: 'info', label: 'Boards', value: `${layout.boards.length} (${formatLength(layout.boardLength)} total)` },
      ],
    });
    sections.push({
      title: 'Framing',
      order: 2,
      collapsed: true,
      fields: [
        {
          kind: 'select',
          label: 'Joists',
          value: r.joistSize,
          options: (Object.keys(JOIST_DEPTH) as JoistSize[]).map((k) => ({ value: k, label: k })),
          set: (v) => edit((x) => (x.joistSize = v as JoistSize)),
        },
        {
          kind: 'select',
          label: 'Joist spacing',
          value: String(r.joistSpacing),
          options: [12, 16, 19.2, 24].map((n) => ({ value: String(n), label: `${n}" on centre` })).concat([12, 16, 19.2, 24].includes(r.joistSpacing) ? [] : [{ value: String(r.joistSpacing), label: `${r.joistSpacing}" on centre` }]),
          set: (v) => edit((x) => (x.joistSpacing = Number(v))),
        },
        { kind: 'checkbox', label: 'Beams', value: r.beams, set: (v) => edit((x) => (x.beams = v)) },
        { kind: 'length', label: 'Maximum beam spacing', value: r.beamSpacing, min: 24, max: 240, set: (v) => edit((x) => (x.beamSpacing = v)) },
        { kind: 'checkbox', label: 'Posts on footings', value: r.posts, set: (v) => edit((x) => (x.posts = v)) },
        { kind: 'length', label: 'Maximum post spacing', value: r.postSpacing, min: 24, max: 240, set: (v) => edit((x) => (x.postSpacing = v)) },
        { kind: 'checkbox', label: 'Skirt (boards down to grade)', value: r.skirt, set: (v) => edit((x) => (x.skirt = v)) },
        { kind: 'info', label: 'Joists', value: `${layout.joists.length}, ${layout.posts.length} posts, ${layout.footings.length} footings` },
      ],
    });
    const railFields: Field[] = [{ kind: 'checkbox', label: 'Railing on the open edges', value: r.railing, set: (v) => edit((x) => (x.railing = v)) }];
    if (r.railing) {
      railFields.push(
        {
          kind: 'select',
          label: 'Style',
          value: r.railingStyle,
          options: (Object.keys(RAILING_LABEL) as RailingStyle[]).map((k) => ({ value: k, label: RAILING_LABEL[k] })),
          set: (v) =>
            edit((x) => {
              x.railingStyle = v as RailingStyle;
            }),
        },
        { kind: 'length', label: 'Height', value: r.railingHeight, min: 12, max: 72, set: (v) => edit((x) => (x.railingHeight = v)) },
        { kind: 'material', label: 'Material', value: r.railingMaterial, set: (v) => edit((x) => (v ? (x.railingMaterial = v) : delete x.railingMaterial)) },
        { kind: 'info', label: 'Length', value: formatLength(layout.railRuns.reduce((s, q) => s + dist(q.a, q.b), 0)) },
      );
    }
    sections.push({ title: 'Railing', order: 3, fields: railFields });
    const stepFields: Field[] = [
      {
        kind: 'select',
        label: 'Steps on',
        value: r.steps ? String(r.steps.edge) : 'none',
        options: [
          { value: 'none', label: 'No steps' },
          ...deck.pts.map((p, i) => ({
            value: String(i),
            label: `${edgeSide(deck, i)} edge (${formatLength(dist(p, deck.pts[(i + 1) % deck.pts.length]))})${layout.attached[i] ? ' – along the house' : ''}`,
          })),
        ],
        set: (v) =>
          edit((x) => {
            if (v === 'none') x.steps = null;
            else x.steps = { edge: Number(v), width: x.steps?.width ?? (x.kind === 'porch' ? 60 : 48), at: x.steps?.at ?? 0.5 };
          }),
      },
    ];
    if (r.steps) {
      stepFields.push(
        { kind: 'length', label: 'Width', value: r.steps.width, min: 18, max: 600, set: (v) => edit((x) => x.steps && (x.steps.width = v)) },
        { kind: 'number', label: 'Position along the edge', value: Math.round(r.steps.at * 100), min: 0, max: 100, step: 5, unit: '%', set: (v) => edit((x) => x.steps && (x.steps.at = v / 100)) },
      );
      if (layout.steps) stepFields.push({ kind: 'info', label: 'Risers', value: `${layout.steps.risers} × ${formatLength(layout.steps.rise)}` });
      else stepFields.push({ kind: 'info', label: 'Risers', value: 'None: the deck is at grade or the edge is too short' });
    } else if (above > 4) {
      stepFields.push({ kind: 'button', label: 'Add steps', run: () => edit((x) => (x.steps = defaultSteps(app, x) ?? { edge: 0, width: 48, at: 0.5 })) });
    }
    sections.push({ title: 'Steps', order: 4, fields: stepFields });
  }
  const actions: Field[] = [];
  if (deck.kind !== 'patio') {
    actions.push({
      kind: 'button',
      label: `Convert to a ${label} room (Deck Railing)`,
      primary: true,
      run: () => {
        const tagId = convertDeckToRoom(app, id);
        if (tagId) {
          app.select({ type: 'room', id: tagId });
          app.ui.toast(`Converted to a ${label} room: edit its railings segment by segment, and its planking and supports in the Room Specification.`, 'success');
        }
      },
    });
  }
  actions.push({ kind: 'button', label: `Delete ${label.toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
  sections.push({ title: 'Actions', order: 9, fields: actions });
  return sections;
}
