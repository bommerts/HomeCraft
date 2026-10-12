import { afterEach, describe, expect, it } from 'vitest';
import { emptyPlan } from '../../core/model';
import { calloutOutline, scheduleRows, textBoxOf } from './draw';
import { expandMacros, setMacroEnv, validMacroName } from './macros';
import type { CalloutNote, NoteNote, NoteSchedule, TextNote } from './types';
import './data';

afterEach(() => setMacroEnv({}));

describe('text macros', () => {
  it('expands user-defined and global macros, leaving unknown ones and plain percentages alone', () => {
    const d = emptyPlan();
    d.settings.textMacros = [
      { name: 'firm', value: 'ACME Design' },
      { name: 'stamp', value: '%firm% - %floor_name%' },
    ];
    setMacroEnv({ settings: () => d.settings, fileName: () => 'Lake House', levelName: (id) => (id === 'L1' ? 'Floor 1' : undefined), now: () => new Date(2026, 9, 12) });
    expect(expandMacros('Drawn by %firm%', 'L1')).toBe('Drawn by ACME Design');
    expect(expandMacros('%stamp%', 'L1')).toBe('ACME Design - Floor 1');
    expect(expandMacros('%file% / %nope%', 'L1')).toBe('Lake House / %nope%');
    expect(expandMacros('slope 2% to 5% max', 'L1')).toBe('slope 2% to 5% max');
    expect(expandMacros('45%degree%', 'L1')).toBe('45°');
    expect(expandMacros('%date.long%', 'L1')).toContain('2026');
    // A macro that names itself stops after a few levels instead of looping.
    d.settings.textMacros.push({ name: 'loop', value: 'x%loop%' });
    expect(expandMacros('%loop%', 'L1')).toBe('xxxxx%loop%');
    expect(validMacroName('client.name')).toBe(true);
    expect(validMacroName('2nd')).toBe(false);
    expect(validMacroName('a b')).toBe(false);
  });

  it('sizes and draws text, callouts and note schedules with the expanded text', () => {
    const d = emptyPlan();
    d.settings.textMacros = [{ name: 'long', value: 'A MUCH LONGER PIECE OF TEXT' }];
    setMacroEnv({ settings: () => d.settings });
    const t: TextNote = { kind: 'text', id: 't', levelId: 'L1', at: { x: 0, y: 0 }, text: '%long%', size: 6 };
    const plain: TextNote = { ...t, text: 'A MUCH LONGER PIECE OF TEXT' };
    const b = textBoxOf(d.settings, t);
    expect(b.lines).toEqual(['A MUCH LONGER PIECE OF TEXT']);
    expect(b.x1 - b.x0).toBeCloseTo(textBoxOf(d.settings, plain).x1 - textBoxOf(d.settings, plain).x0);
    const c: CalloutNote = { kind: 'callout', id: 'c', levelId: 'L1', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: '%long%', size: 6, shape: 'box' };
    const width = (o: { x: number }[]): number => Math.max(...o.map((p) => p.x)) - Math.min(...o.map((p) => p.x));
    expect(width(calloutOutline(c))).toBeCloseTo(width(calloutOutline({ ...c, text: 'A MUCH LONGER PIECE OF TEXT' })));
    const n: NoteNote = { kind: 'note', id: 'n', levelId: 'L1', at: { x: 0, y: 0 }, tip: { x: 0, y: 0 }, text: 'See %long%', size: 6 };
    d.annotations = [n];
    const sch: NoteSchedule = { kind: 'note-schedule', id: 's', levelId: 'L1', at: { x: 0, y: 0 }, size: 6 };
    expect(scheduleRows(d, sch)[0].text).toBe('See A MUCH LONGER PIECE OF TEXT');
    // The objects keep the macro itself.
    expect(t.text).toBe('%long%');
  });
});
