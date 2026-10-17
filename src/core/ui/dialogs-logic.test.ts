// Pure logic behind the Chief-style Specification, Default Settings and
// Preferences dialogs (docs/UI-REFERENCE.md §8): math in fields, Number Style
// formats, section → panel mapping, the Default Settings tree, the
// Preferences panels and multi-selection "No Change" merging.

import { describe, expect, it } from 'vitest';
import type { App } from '../app';
import { PlanStore, samplePlan } from '../model';
import type { Field } from '../registry';
import { parseLength } from '../units';
import { commonValue, evalFieldText, formatDMS, isNoChangeText, MIXED, parseDMS, parseFactor } from './field-math';
import { isNoChange } from './fields';
import {
  buildDefaultsTree,
  DEFAULTS_PATHS,
  DEFAULTS_PLACEHOLDERS,
  defaultsPathOf,
  filterDefaultsTree,
  findDefaultsNode,
  groupPrefs,
  LIVE_PREFS_PANELS,
  PREFS_PANELS,
  PREFS_PATHS,
  sectionIdsUnder,
} from './settings-trees';
import { collectSections, mergeField, mergeSections, type SourcedSection } from './spec-merge';
import { cleanTitle, groupPanels, panelFor, SHARED_PROVIDERS, SHARED_TITLES, SPEC_PANELS, specTitle, tableFor } from './spec-panels';

const len = (t: string): number | null => parseLength(t, 'ft-in');

describe('math in fields [M p.20]', () => {
  it('reads plain values first', () => {
    expect(evalFieldText("12' 6\"", len)).toBe(150);
    expect(evalFieldText("12'-6 1/2\"", len)).toBe(150.5);
    expect(evalFieldText('-6', len)).toBe(-6);
  });
  it('adds and subtracts, with or without units', () => {
    expect(evalFieldText("8' + 12", len)).toBe(108);
    expect(evalFieldText("8'+1'", len)).toBe(108);
    expect(evalFieldText('36-6', len)).toBe(30);
    expect(evalFieldText("12' 6 - 6\"", len)).toBe(144);
  });
  it('multiplies by a factor on either side', () => {
    expect(evalFieldText('36*2', len)).toBe(72);
    expect(evalFieldText("2 * 3'", len)).toBe(72);
  });
  it('divides only with a space before the slash', () => {
    expect(evalFieldText('36 /2', len)).toBe(18);
    expect(evalFieldText('36 / 4', len)).toBe(9);
    expect(evalFieldText('36 /0', len)).toBeNull();
  });
  it('allows one operation only', () => {
    expect(evalFieldText('1+2+3', len)).toBeNull();
    expect(evalFieldText('abc', len)).toBeNull();
    expect(evalFieldText('', len)).toBeNull();
  });
  it('works for plain numbers', () => {
    const num = (t: string): number | null => (t.trim() && Number.isFinite(Number(t)) ? Number(t) : null);
    expect(evalFieldText('6 + 0.5', num)).toBe(6.5);
    expect(evalFieldText('12 /4', num)).toBe(3);
    expect(parseFactor('1.5')).toBe(1.5);
    expect(parseFactor('2"')).toBeNull();
  });
});

describe('No Change and Number Style', () => {
  it('N restores No Change', () => {
    expect(isNoChangeText('n')).toBe(true);
    expect(isNoChangeText(' No Change ')).toBe(true);
    expect(isNoChangeText('no')).toBe(false);
  });
  it('finds the common value', () => {
    expect(commonValue([3, 3, 3])).toBe(3);
    expect(commonValue([3, 4])).toBe(MIXED);
    expect(commonValue([{ a: 1 }, { a: 1 }])).toEqual({ a: 1 });
  });
  it('formats and parses degrees/minutes/seconds', () => {
    expect(formatDMS(45)).toBe('45°');
    expect(formatDMS(12.5)).toBe("12°30'");
    expect(formatDMS(-12.5042)).toBe('-12°30\'15"');
    expect(parseDMS("12°30'15\"")).toBeCloseTo(12.5042, 3);
    expect(parseDMS('12d30m')).toBeCloseTo(12.5, 6);
    expect(parseDMS('45')).toBe(45);
    expect(parseDMS('-7.5°')).toBe(-7.5);
    expect(parseDMS('x')).toBeNull();
  });
});

describe('Specification dialog panels (§8.2)', () => {
  it('every table rule points at a panel of its own dialog', () => {
    for (const [type, t] of Object.entries(SPEC_PANELS)) {
      for (const panel of [...Object.values(t.titles ?? {}), ...Object.values(t.providers ?? {})]) {
        expect(t.panels, `${type} → ${panel}`).toContain(panel === 'General' ? t.general ?? 'General' : panel);
      }
      expect(t.panels[0]).toBe(t.general ?? 'General');
    }
  });

  it('places every section title our features register in a Chief panel', () => {
    // Static section titles of every registerProps provider (dynamic, entity-named first sections are the General panel).
    const known: Record<string, string[]> = {
      wall: ['Wall Type', 'Pony Wall', 'Roof', 'Foundation', 'Railing Style', 'Framing', 'Surface Materials'],
      opening: ['Door', 'Window', 'Glass & Lites', 'Arch', 'Casing & Sill', 'Label', 'Framing', 'Surface Materials'],
      room: ['Ceiling', 'Label', 'Moldings', 'Framing', 'Surface Materials'],
      object: ['Cabinet', 'Doors & Drawers', 'Countertop & Backsplash', 'Finish', 'Electrical', 'Light', 'Plant Information', 'Plant Growth', 'Surface Materials'],
      roofPlane: ['Surface Materials'],
      stair: ['Style and Materials', 'Railings', 'Plan Display and Stairwell', 'Stairwell', 'Actions'],
      camera: ['View'],
      dimension: ['Locating'],
      deck: ['Paving', 'Decking', 'Framing', 'Railing', 'Steps', 'Actions'],
      cad: ['Line Style'],
      'cad-import': ['DXF Layers (3 hidden)'],
      terrain: ['Contours', 'Materials', 'Elevation data'],
      fence: ['Gates'],
      walkpath: ['Walkthrough'],
    };
    for (const [type, titles] of Object.entries(known)) {
      const panels = tableFor(type).panels;
      for (const title of titles) {
        const p = panelFor(type, { title, provider: 'x' }, false);
        expect(panels, `${type}: "${title}" → "${p}"`).toContain(p);
      }
    }
    // Providers that always land in one panel.
    expect(panelFor('room', { title: 'Materials', provider: 'estimating-room' }, false)).toBe('Components');
    expect(panelFor('wall', { title: 'Anything', provider: 'materials.surfaces' }, false)).toBe(SHARED_PROVIDERS['materials.surfaces']);
    expect(SHARED_TITLES['Surface Materials']).toBe('Materials');
  });

  it('groups sections in Chief order with the entity section as General', () => {
    const panels = groupPanels('opening', [
      { title: 'Hinged Door', provider: 'opening' },
      { title: 'Door', provider: 'door-window-library' },
      { title: 'Glass & Lites', provider: 'door-window-library' },
      { title: 'Casing & Sill', provider: 'door-window-library' },
      { title: 'Label', provider: 'door-window-library' },
      { title: 'Framing', provider: 'framing-opening' },
      { title: 'Surface Materials', provider: 'materials.surfaces' },
      { title: 'Something New', provider: 'future' },
    ]);
    expect(panels.map((p) => p.name)).toEqual(['General', 'Options', 'Casing', 'Lites', 'Framing', 'Something New', 'Materials', 'Label']);
  });

  it('concatenates sections that share a panel and honours section.panel', () => {
    const panels = groupPanels('room', [
      { title: 'Room', provider: 'room' },
      { title: 'Ceiling', provider: 'ceilings' },
      { title: 'Framing', provider: 'framing-room' },
      { title: 'Notes', provider: 'x', panel: 'Object Information' },
    ]);
    expect(panels.map((p) => [p.name, p.sections.length])).toEqual([
      ['General', 1],
      ['Structure', 2],
      ['Object Information', 1],
    ]);
  });

  it('names dialogs like Chief', () => {
    expect(specTitle('wall', ['Wall', 'Wall'])).toBe('Wall Specification');
    expect(specTitle('room', ['Kitchen'])).toBe('Room Specification');
    expect(specTitle('object', ['Base Cabinet'])).toBe('Base Cabinet Specification');
    expect(specTitle('wall', ['Wall', 'Railing'], 'Wall')).toBe('Wall Specification');
    expect(cleanTitle('DXF Layers (3 hidden)')).toBe('DXF Layers');
  });
});

describe('multi-selection merging', () => {
  const lengthField = (value: number, log: number[]): Field => ({ kind: 'length', label: 'Height', value, set: (v) => log.push(v) });

  it('shows No Change when values differ and sets every object', () => {
    const log: number[] = [];
    const f = mergeField([lengthField(96, log), lengthField(108, log)])!;
    expect(isNoChange(f)).toBe(true);
    (f as Extract<Field, { kind: 'length' }>).set(100);
    expect(log).toEqual([100, 100]);
    const same = mergeField([lengthField(96, log), lengthField(96, log)])!;
    expect(isNoChange(same)).toBe(false);
    expect((same as { value: number }).value).toBe(96);
  });

  it('keeps only options every object has; drops custom widgets', () => {
    const sel = (opts: string[]): Field => ({ kind: 'select', label: 'Kind', value: opts[0], options: opts.map((o) => ({ value: o, label: o })), set: () => {} });
    const m = mergeField([sel(['a', 'b', 'c']), sel(['a', 'c'])]) as Extract<Field, { kind: 'select' }>;
    expect(m.options.map((o) => o.value)).toEqual(['a', 'c']);
    expect(mergeField([{ kind: 'custom', render: () => {} }, { kind: 'custom', render: () => {} }])).toBeNull();
  });

  it('merges sections by provider (entity sections by position)', () => {
    const sec = (title: string, provider: string, fields: Field[]): SourcedSection => ({ title, provider, fields });
    const a = [sec('Hinged Door', 'opening', [lengthField(80, [])]), sec('Arch', 'dwl', [lengthField(1, [])]), sec('Only A', 'x', [lengthField(1, [])])];
    const b = [sec('Casement Window', 'opening', [lengthField(48, [])]), sec('Arch', 'dwl', [lengthField(1, [])])];
    const merged = mergeSections([a, b]);
    expect(merged.map((s) => s.title)).toEqual(['Hinged Door', 'Arch']);
    expect(isNoChange(merged[0].fields[0])).toBe(true);
  });
});

describe('Default Settings tree (§8.3)', () => {
  const builtIn = Object.keys(DEFAULTS_PATHS).map((id) => ({ id, title: id }));

  it('places every built-in defaults section under a Chief category', () => {
    const tree = buildDefaultsTree(builtIn);
    for (const id of Object.keys(DEFAULTS_PATHS)) {
      const found = findDefaultsNode(tree, id);
      expect(found, id).not.toBeNull();
      expect([...found!.trail, found!.node.label]).toEqual(DEFAULTS_PATHS[id]);
    }
    // Categories alphabetical, as in X18.
    const labels = tree.map((n) => n.label);
    expect(labels).toEqual([...labels].sort((x, y) => x.localeCompare(y)));
    // Placeholders show (greyed) like Chief.
    for (const p of DEFAULTS_PLACEHOLDERS) expect(labels).toContain(p.path[0]);
    expect(tree.find((n) => n.label === 'Structural Member Reporting')?.missing).toBe(true);
    expect(tree.find((n) => n.label === 'Layer Sets')?.action).toBe('layers');
  });

  it('puts unknown sections at their path or title', () => {
    expect(defaultsPathOf({ id: 'x', title: 'Plumbing & HVAC' })).toEqual(['Plumbing and HVAC']);
    expect(defaultsPathOf({ id: 'x', title: 'X', path: ['Walls', 'Glass Wall'] })).toEqual(['Walls', 'Glass Wall']);
    const tree = buildDefaultsTree([...builtIn, { id: 'glass', title: 'Glass', path: ['Walls', 'Glass Wall'] }]);
    const walls = tree.find((n) => n.label === 'Walls')!;
    expect(walls.children.map((c) => c.label)).toEqual(['General Wall Defaults', 'Glass Wall']);
    expect(sectionIdsUnder(walls)).toEqual(['walls', 'glass']);
  });

  it('searches labels, keywords and extra text', () => {
    const tree = buildDefaultsTree(builtIn);
    const hit = filterDefaultsTree(tree, 'riser');
    expect(hit.map((n) => n.label)).toEqual(['Stairs and Ramps']);
    const deep = filterDefaultsTree(tree, 'room labels');
    expect(deep.map((n) => n.label)).toEqual(['Floors and Rooms']);
    expect(deep[0].children.map((c) => c.label)).toEqual(['Room Labels']);
    const byField = filterDefaultsTree(tree, 'ceiling height', (n) => (n.id === 'floors' ? 'Ceiling height (new floors)' : ''));
    expect(byField.flatMap((n) => n.children.map((c) => c.id))).toContain('floors');
    expect(filterDefaultsTree(tree, '')).toBe(tree);
  });
});

describe('Preferences panels (§8.4)', () => {
  it("lists Chief's 25 panels in order, our sections in theirs", () => {
    expect(PREFS_PANELS.length).toBe(25);
    const sections = Object.keys(PREFS_PATHS).map((id) => ({ id, title: id }));
    const panels = groupPrefs(sections);
    expect(panels.slice(0, 25).map((p) => p.name)).toEqual([...PREFS_PANELS]);
    for (const s of sections) expect(panels.find((p) => p.sections.includes(s))?.name, s.id).toBe(PREFS_PATHS[s.id]);
    for (const p of panels) if (LIVE_PREFS_PANELS.has(p.name)) expect(p.live).toBe(true);
    expect(panels.find((p) => p.name === 'Ruby')?.live).toBe(false);
  });

  it('adds panels for sections that name one Chief does not have', () => {
    const panels = groupPrefs([{ id: 'x', title: 'X', path: ['Plugins'] }]);
    expect(panels[panels.length - 1]).toMatchObject({ name: 'Plugins', live: true });
  });
});

describe('registered sections and commands', () => {
  it('place every registered defaults and preferences section in a Chief place', async () => {
    const reg = await import('../registry');
    await import('../commands');
    await import('../../features');
    expect(reg.defaultsSections.all().length).toBeGreaterThan(10);
    expect(reg.commands.get('edit.openObject')?.key).toBe('Ctrl+E');
    const tree = buildDefaultsTree(reg.defaultsSections.sorted());
    for (const s of reg.defaultsSections.all()) {
      const found = findDefaultsNode(tree, s.id);
      expect(found, s.id).not.toBeNull();
      // Built-in sections sit in a Chief category, not at a top level named after their title.
      if (DEFAULTS_PATHS[s.id]) expect(found!.trail[0] ?? found!.node.label).toBe(DEFAULTS_PATHS[s.id][0]);
    }
    const prefs = groupPrefs(reg.prefsSections.sorted());
    for (const s of reg.prefsSections.all()) {
      const panel = prefs.find((p) => p.sections.some((x) => x.id === s.id))!;
      expect((PREFS_PANELS as readonly string[]).includes(panel.name), `${s.id} → ${panel.name}`).toBe(true);
    }
    // Importing every feature takes a few seconds on a loaded machine.
  }, 60_000);
});

describe('real property sections', () => {
  it('map the core features to Chief panels', async () => {
    await import('../../features/walls/index');
    await import('../../features/openings/index');
    await import('../../features/rooms/index');
    const store = new PlanStore();
    store.load(samplePlan());
    const prefs = { get: () => undefined, set: () => {}, onChange: () => {}, data: {} };
    const view3d = { root: { traverse: () => {} }, ensureBuilt: () => {} };
    const app = { store, levelId: store.data.levels[0].id, prefs, view3d, editor: { zoom: 1 } } as unknown as App;
    const wall = store.data.walls[0];
    const panels = groupPanels('wall', collectSections(app, { type: 'wall', id: wall.id }));
    expect(panels[0]?.name).toBe('General');
    const o = store.data.openings[0];
    const op = groupPanels('opening', collectSections(app, { type: 'opening', id: o.id }));
    expect(op[0]?.name).toBe('General');
    // With every feature loaded (previous test), each real section lands in one of Chief's panels.
    const check = (type: string, id: string): void => {
      for (const p of groupPanels(type, collectSections(app, { type, id }))) expect(tableFor(type).panels, `${type}: ${p.name}`).toContain(p.name);
    };
    for (const w of store.data.walls) check('wall', w.id);
    for (const x of store.data.openings) check('opening', x.id);
    for (const t of store.data.roomTags) check('room', t.id);
  });
});
