// The Dialog Number/Angle Style dialog [M p.156], opened by the Number
// Style… button at the bottom of the paneled dialogs. Its settings are
// global and last for this session only: they change how distances and
// angles show in dialog fields (not how they may be typed).

import type { UnitSystem } from '../app';
import { unitSystem } from '../units';
import { dialogButton, openFrame } from './dialog';
import { getNumberStyle, setNumberStyle } from './fields';
import type { AngleStyle, NumberStyle } from './field-math';

const UNIT_LABELS: Record<UnitSystem, string> = {
  'ft-in': 'Feet and Fractional Inches',
  in: 'Fractional Inches',
  mm: 'Millimeters',
  cm: 'Centimeters',
  m: 'Meters',
};

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function selectRow(label: string, options: [string, string][], value: string, set: (v: string) => void): { row: HTMLElement; sel: HTMLSelectElement } {
  const row = h('div', 'fld fld-select');
  const id = `ns-${Math.random().toString(36).slice(2, 9)}`;
  const l = h('label', 'fld-label', label);
  l.htmlFor = id;
  const sel = h('select', 'fld-input');
  sel.id = id;
  for (const [v, t] of options) {
    const o = h('option', '', t);
    o.value = v;
    sel.append(o);
  }
  sel.value = value;
  sel.addEventListener('change', () => set(sel.value));
  sel.addEventListener('keydown', (e) => e.stopPropagation());
  row.append(l, sel);
  return { row, sel };
}

/** Open the Dialog Number/Angle Style dialog. */
export function openNumberStyleDialog(): void {
  const draft: NumberStyle = getNumberStyle();
  const frame = openFrame({ title: 'Dialog Number/Angle Style', className: 'cdlg-small', width: 380, onCancel: () => frame.close() });
  const dist = h('fieldset', 'cdlg-group');
  dist.append(h('legend', '', 'Distances'));
  const distFields = h('div', 'cdlg-fields');
  const unitOpts: [string, string][] = [['', 'Use Preferences'],...(Object.keys(UNIT_LABELS) as UnitSystem[]).map((u) => [u, UNIT_LABELS[u]] as [string, string])];
  const units = selectRow('Format', unitOpts, draft.units ?? '', (v) => {
    draft.units = (v || null) as UnitSystem | null;
    sync();
  });
  const accuracy = selectRow(
    'Accuracy',
    [
      ['', 'Use Preferences'],
      ['2', '1/2"'],
      ['4', '1/4"'],
      ['8', '1/8"'],
      ['16', '1/16"'],
    ],
    draft.fraction ? String(draft.fraction) : '',
    (v) => (draft.fraction = v ? Number(v) : null),
  );
  distFields.append(units.row, accuracy.row);
  dist.append(distFields);
  const ang = h('fieldset', 'cdlg-group');
  ang.append(h('legend', '', 'Angles'));
  const angFields = h('div', 'cdlg-fields');
  angFields.append(
    selectRow(
      'Format',
      [
        ['decimal', 'Decimal Degrees'],
        ['dms', 'Degrees/Minutes/Seconds'],
      ],
      draft.angle,
      (v) => (draft.angle = v as AngleStyle),
    ).row,
  );
  ang.append(angFields);
  const note = h('p', 'cdlg-note', 'These settings control how values display in dialogs for this session. Values can still be typed in any unit.');
  frame.body.append(dist, ang, note);
  const sync = (): void => {
    const metric = draft.units === 'mm' || draft.units === 'cm' || draft.units === 'm' || (!draft.units && ['mm', 'cm', 'm'].includes(unitSystem()));
    accuracy.sel.disabled = metric;
  };
  sync();
  frame.footerRight.append(
    dialogButton(
      'OK',
      () => {
        frame.close();
        setNumberStyle(draft);
      },
      { primary: true },
    ),
    dialogButton('Cancel', () => frame.close()),
  );
  frame.onKey = (e) => {
    if (e.key === 'Enter' && (e.target as HTMLElement | null)?.tagName !== 'BUTTON') {
      frame.close();
      setNumberStyle(draft);
      return true;
    }
    return false;
  };
  units.sel.focus();
}
