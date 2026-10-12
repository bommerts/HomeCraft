import { beforeAll, describe, expect, it } from 'vitest';
import { loadAllRegistries } from './chief-test-env';

type PC = typeof import('./plan-commands');
type SP = typeof import('./spec-preview');
type TB = typeof import('./chief-toolbars');
let pc: PC;
let sp: SP;
let tb: TB;

beforeAll(async () => {
  await loadAllRegistries();
  pc = await import('./plan-commands');
  sp = await import('./spec-preview');
  tb = await import('./chief-toolbars');
});

const close = (a: { x: number; y: number } | null, x: number, y: number): void => {
  expect(a).not.toBeNull();
  expect(a!.x).toBeCloseTo(x, 6);
  expect(a!.y).toBeCloseTo(y, 6);
};

describe('Input Line', () => {
  const base = { start: null, lastAngle: 0, method: 'relative' as const, polar: true, x: 0, y: 0, distance: 120, angle: '0' };
  it('draws polar lines counter-clockwise from east (plan y runs down)', () => {
    close(pc.inputLineEnd({ ...base }, { x: 0, y: 0 }, 0), 120, 0);
    close(pc.inputLineEnd({ ...base, angle: '90' }, { x: 10, y: 10 }, 0), 10, -110);
    close(pc.inputLineEnd({ ...base, angle: '180°' }, { x: 0, y: 0 }, 0), -120, 0);
  });
  it('accepts bearings, following the plan north', () => {
    close(pc.inputLineEnd({ ...base, angle: 'N 90d E' }, { x: 0, y: 0 }, 0), 120, 0);
    close(pc.inputLineEnd({ ...base, angle: 'N 0d E' }, { x: 0, y: 0 }, 0), 0, -120);
    // North turned 90 degrees clockwise: due north points along +x.
    close(pc.inputLineEnd({ ...base, angle: 'N 0d E' }, { x: 0, y: 0 }, 90), 120, 0);
  });
  it('measures from the previous line, and takes absolute or relative X/Y', () => {
    close(pc.inputLineEnd({ ...base, method: 'previous', lastAngle: Math.PI / 2, angle: '90' }, { x: 0, y: 0 }, 0), -120, 0);
    close(pc.inputLineEnd({ ...base, method: 'absolute', x: 30, y: 40 }, { x: 5, y: 5 }, 0), 30, 40);
    close(pc.inputLineEnd({ ...base, polar: false, x: 30, y: 40 }, { x: 5, y: 5 }, 0), 35, 45);
  });
  it('needs a distance and a readable angle', () => {
    expect(pc.inputLineEnd({ ...base, distance: 0 }, { x: 0, y: 0 }, 0)).toBeNull();
    expect(pc.inputLineEnd({ ...base, angle: 'north-ish' }, { x: 0, y: 0 }, 0)).toBeNull();
  });
});

describe('Find/Replace Text', () => {
  const d = {
    levels: [{ id: 'L1', name: 'Floor 1' }],
    texts: [
      { id: 't1', levelId: 'L1', text: 'Kitchen Island' },
      { id: 't2', levelId: 'L1', text: 'Pantry' },
    ],
    roomTags: [{ id: 'r1', levelId: 'L1', name: 'kitchen' }],
    walls: [{ id: 'w1', levelId: 'L1' }],
  };
  it('finds text in text fields of plan objects, never in floors', () => {
    expect(pc.findText(d, 'kitchen', false).map((m) => `${m.key}:${m.id}:${m.field}`)).toEqual(['texts:t1:text', 'roomTags:r1:name']);
    expect(pc.findText(d, 'Kitchen', true).map((m) => m.id)).toEqual(['t1']);
    expect(pc.findText(d, 'Floor', false)).toEqual([]);
  });
  it('replaces every occurrence, literally', () => {
    expect(pc.replaceText('Kitchen and kitchen', 'kitchen', 'Galley', false)).toBe('Galley and Galley');
    expect(pc.replaceText('a.b a.b', 'a.b', '$1', true)).toBe('$1 $1');
  });
});

describe('Specification preview', () => {
  it('looks at an object from its front, whatever its rotation', () => {
    const v0 = sp.frontView(0);
    expect(v0.z).toBeGreaterThan(0.6); // front of an unturned object faces +Z (plan +y)
    const v180 = sp.frontView(Math.PI);
    expect(v180.z).toBeLessThan(-0.6); // turned around (a cabinet on the bottom wall)
    const v90 = sp.frontView(Math.PI / 2);
    expect(v90.x).toBeLessThan(-0.6);
    for (const v of [v0, v90, v180]) expect(v.y).toBeGreaterThan(0.2);
  });
  it('builds from a plan narrowed to the edited objects', () => {
    const d = { levels: [{ id: 'L1' }], objects: [{ id: 'a' }, { id: 'b' }], walls: [{ id: 'w1' }, { id: 'w2' }], materials: { 'a:body': 'oak' } };
    const n = sp.narrowPlan(d as never, new Set(['a'])) as unknown as typeof d;
    expect(n.objects.map((o) => o.id)).toEqual(['a']);
    expect(n.walls).toBe(d.walls);
    expect(n.levels).toBe(d.levels);
    expect(n.materials).toBe(d.materials);
  });
  it('never offers a blank rendering technique', () => {
    expect(sp.validTechnique('glass')).toBe('glass');
    expect(sp.validTechnique('')).toBe('standard');
    expect(sp.validTechnique(undefined)).toBe('standard');
  });
});

describe('Child Tool Palette family', () => {
  it('shows the active tool family, keeping the current one when it holds the tool', () => {
    expect(tb.paletteFamilyFor('outlet', 'wall', 'default')).toBe('electrical');
    expect(tb.paletteFamilyFor('pipe', 'electrical', 'default')).toBe('plumbing');
    expect(tb.paletteFamilyFor('paint', 'wall', 'default')).toBe('painter');
    expect(tb.paletteFamilyFor('select', 'painter', 'default')).toBeUndefined();
    // Beam is in Framing (default toolbars) and Structure (Extended): the current family wins.
    expect(tb.paletteFamilyFor('beam', 'structure', 'extended')).toBe('structure');
    expect(tb.paletteFamilyFor('beam', 'wall', 'default')).toBe('framing');
  });
});
