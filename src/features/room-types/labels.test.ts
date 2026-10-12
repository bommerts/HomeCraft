import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore } from '../../core/model';
import {
  fitLabel,
  formatRoomDims,
  formatRoomLength,
  labelAnchor,
  labelParts,
  LABEL_DEFAULTS,
  layoutLabel,
  migrateLabelDefaults,
  movedLabelSpec,
  roomDimsText,
  roomFrame,
  setLabelRelative,
  standardArea,
  type LabelLine,
} from './labels';
import { roomStandardArea } from './area';

const rect = (x: number, y: number, w: number, h: number): Vec2[] => [
  { x, y },
  { x: x + w, y },
  { x: x + w, y: y + h },
  { x, y: y + h },
];

function rotate(poly: Vec2[], a: number): Vec2[] {
  const c = Math.cos(a);
  const s = Math.sin(a);
  return poly.map((p) => ({ x: p.x * c - p.y * s, y: p.x * s + p.y * c }));
}

describe('room dimension text', () => {
  it('writes feet-inches with a dash, to the inch', () => {
    expect(formatRoomLength(148, 'ft-in')).toBe(`12'-4"`);
    expect(formatRoomLength(120, 'ft-in')).toBe(`10'-0"`);
    expect(formatRoomLength(119.6, 'ft-in')).toBe(`10'-0"`);
    expect(formatRoomLength(8, 'ft-in')).toBe(`0'-8"`);
  });

  it('labels a rectangle width x depth', () => {
    expect(roomDimsText(rect(0, 0, 148, 120), 'ft-in')).toBe(`12'-4" x 10'-0"`);
  });

  it('puts the horizontal extent first even when the long walls run up the screen', () => {
    expect(roomDimsText(rect(0, 0, 120, 240), 'ft-in')).toBe(`10'-0" x 20'-0"`);
  });

  it('measures an L-shaped room by its overall extents along its longest wall', () => {
    // 20' x 16' overall with a 8' x 6' notch out of one corner.
    const L: Vec2[] = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 120 },
      { x: 144, y: 120 },
      { x: 144, y: 192 },
      { x: 0, y: 192 },
    ];
    expect(roomDimsText(L, 'ft-in')).toBe(`20'-0" x 16'-0"`);
  });

  it('reports a room drawn at an angle at its true size', () => {
    const r = rotate(rect(0, 0, 148, 120), Math.PI / 6);
    const f = roomFrame(r);
    expect(f.width).toBeCloseTo(148, 6);
    expect(f.depth).toBeCloseTo(120, 6);
    expect(f.angle).toBeCloseTo(Math.PI / 6, 6);
    expect(roomDimsText(r, 'ft-in')).toBe(`12'-4" x 10'-0"`);
  });

  it('follows the unit preference', () => {
    expect(formatRoomDims(148, 120, 'mm')).toBe('3759 x 3048 mm');
    expect(formatRoomDims(148, 120, 'm')).toBe('3.76 x 3.05 m');
    expect(formatRoomDims(148, 120, 'in')).toBe(`148" x 120"`);
  });
});

describe('room areas', () => {
  it('standard area reaches the outside face of exterior walls only', () => {
    const center = rect(0, 0, 120, 120);
    // Positive area in x/y algebra: interior on the left of each edge.
    expect(standardArea(center, [true, true, true, true], [6, 6, 6, 6])).toBeCloseTo(126 * 126, 6);
    expect(standardArea(center, [true, false, false, false], [6, 6, 6, 6])).toBeCloseTo(120 * 123, 6);
  });

  it('computes standard area for detected rooms', () => {
    const d = emptyPlan();
    const pts = rect(0, 0, 240, 144);
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    addWall(d, 'L1', { x: 120, y: 0 }, { x: 120, y: 144 }, 4, 96);
    const store = new PlanStore();
    store.load(d);
    const ext = new Set(store.exteriorWalls('L1').map((w) => w.id));
    const rooms = store.rooms('L1');
    expect(rooms).toHaveLength(2);
    const total = rooms.reduce((s, r) => s + roomStandardArea(store, r, ext), 0);
    // The whole footprint: 246 x 150.
    expect(total).toBeCloseTo(246 * 150, 3);
  });
});

describe('label layout', () => {
  const lines = (): LabelLine[] => [
    { text: 'Primary Bedroom', size: 9, bold: true, layer: 'room-labels' },
    { text: `12'-4" x 10'-0"`, size: 6.5, bold: false, layer: 'room-dims' },
    { text: '124 sq ft', size: 6.5, bold: false, layer: 'room-labels' },
  ];

  it('keeps full size in a roomy room', () => {
    const out = fitLabel(lines(), 200, 200);
    expect(out).toHaveLength(3);
    expect(out[0].size).toBe(9);
  });

  it('shrinks, then drops the area and dimensions in a tight room', () => {
    const shrunk = fitLabel(lines(), 70, 60);
    expect(shrunk[0].size).toBeLessThan(9);
    const tiny = fitLabel(lines(), 40, 14);
    expect(tiny.length).toBeLessThan(3);
    expect(tiny[0].text).toBe('Primary Bedroom');
  });

  it('per-room toggles override the plan defaults', () => {
    expect(labelParts(undefined, LABEL_DEFAULTS)).toEqual({ name: true, dims: true, area: true });
    expect(labelParts({ id: 'r', levelId: 'L1', at: { x: 0, y: 0 }, labelOptions: { dims: false } }, LABEL_DEFAULTS)).toEqual({ name: true, dims: false, area: true });
    // A room type's label content sits between the two.
    expect(labelParts({ id: 'r', levelId: 'L1', at: { x: 0, y: 0 } }, LABEL_DEFAULTS, { area: false })).toEqual({ name: true, dims: true, area: false });
  });
});

describe('room label position', () => {
  const c = { x: 100, y: 50 };

  it('is relative to the room centre unless fixed', () => {
    expect(labelAnchor(c, undefined)).toEqual(c);
    expect(labelAnchor(c, { x: 10, y: -5 })).toEqual({ x: 110, y: 45 });
    expect(labelAnchor(c, { absolute: true, x: 7, y: 8 })).toEqual({ x: 7, y: 8 });
  });

  it('moves by a drag, keeping Relative or Absolute', () => {
    expect(movedLabelSpec(undefined, c, { x: 12, y: 0 })).toEqual({ x: 12 });
    expect(movedLabelSpec({ absolute: true, x: 7, y: 8 }, c, { x: 1, y: 2 })).toEqual({ absolute: true, x: 8, y: 10 });
    // Back to the centre: nothing left to store.
    expect(movedLabelSpec({ x: 12 }, c, { x: -12, y: 0 })).toBeUndefined();
  });

  it('switches between Relative and Absolute without moving', () => {
    const abs = setLabelRelative({ x: 10, y: 0, angle: 30 }, c, false)!;
    expect(abs).toEqual({ absolute: true, x: 110, y: 50, angle: 30 });
    expect(setLabelRelative(abs, c, true)).toEqual({ x: 10, angle: 30 });
  });

  it('lays lines out down the label and turns them with it', () => {
    const lines: LabelLine[] = [
      { text: 'Kitchen', size: 9, bold: true, layer: 'room-labels' },
      { text: '12 x 10', size: 6.5, bold: false, layer: 'room-dims' },
    ];
    const flat = layoutLabel(lines, c, 0);
    expect(flat.lines[0].at.y).toBeLessThan(flat.lines[1].at.y);
    expect(flat.lines[0].at.x).toBeCloseTo(100, 9);
    const turned = layoutLabel(lines, c, 90);
    // Turned 90° clockwise on screen: the second line sits to the left of the first.
    expect(turned.lines[1].at.x).toBeLessThan(turned.lines[0].at.x);
    expect(turned.box).toHaveLength(4);
  });
});

describe('room label defaults', () => {
  it('hide Unspecified rooms like Chief, also in plans saved before', () => {
    expect(LABEL_DEFAULTS.unspecified).toBe('none');
    expect(migrateLabelDefaults({ ...LABEL_DEFAULTS, unspecified: 'size', rev: undefined }).unspecified).toBe('none');
    // A choice made since is kept.
    expect(migrateLabelDefaults({ ...LABEL_DEFAULTS, unspecified: 'size', rev: 2 }).unspecified).toBe('size');
  });
});
