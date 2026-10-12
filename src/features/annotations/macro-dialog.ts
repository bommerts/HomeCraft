// CAD > Text > Text Macro Management (Chief X18 [M p.1455]): the plan's
// User Defined macros (name, Macro Value and Expanded Macro Value; Edit,
// New, Copy, Delete) and the Global macros they can use. One undo step on
// OK, Cancel discards. The Edit Text Macro dialog has Name, Value and an
// Insert menu of the other macros.

import type { App } from '../../core/app';
import { registerCommand, type Field } from '../../core/registry';
import { dialogButton } from '../../core/ui/dialog';
import { PaneledDialog } from '../../core/ui/paneled';
import { hintField } from './data';
import { expandMacros, GLOBAL_MACROS, userMacros, validMacroName, type TextMacro } from './macros';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Edit Text Macro: returns the edited macro, or null on Cancel. */
async function editMacro(app: App, start: TextMacro, taken: string[], title: string): Promise<TextMacro | null> {
  const st = { ...start };
  for (;;) {
    const fields: Field[] = [
      { kind: 'text', label: 'Name', value: st.name, set: (v) => (st.name = v.trim()) },
      { kind: 'text', label: 'Value', value: st.value, multiline: true, set: (v) => (st.value = v) },
      {
        kind: 'select',
        label: 'Insert',
        value: '',
        options: [
          { value: '', label: 'Insert Macro…' },
          ...userMacros(app.store.data.settings)
            .filter((m) => m.name !== start.name)
            .map((m) => ({ value: m.name, label: `User Defined: ${m.name}` })),
          ...GLOBAL_MACROS.map((g) => ({ value: g.name, label: `${g.group}: ${g.label}` })),
        ],
        set: (v) => v && (st.value = `${st.value}%${v}%`),
      },
      hintField('Text macros are named pieces of text. Type %name% in any text, callout, marker or note to show a macro; it updates everywhere when the macro changes.'),
    ];
    const res = await app.ui.dialog({
      title,
      width: '460px',
      sections: [{ title: 'Text Macro', fields }],
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (res !== 'ok') return null;
    if (!validMacroName(st.name)) {
      app.ui.toast('A macro name uses letters, digits, "_" and "." and starts with a letter.', 'error');
      continue;
    }
    if (taken.includes(st.name) || GLOBAL_MACROS.some((g) => g.name === st.name)) {
      app.ui.toast(`There is already a macro named "${st.name}".`, 'error');
      continue;
    }
    return st;
  }
}

let open = false;

export function openTextMacroManagement(app: App): Promise<void> {
  if (open) return Promise.resolve();
  open = true;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  let selected = userMacros(store.data.settings)[0]?.name ?? '';
  let busy = false;
  let dlg: PaneledDialog | null = null;
  const refresh = (): void => dlg?.refresh();
  const setMacros = (fn: (l: TextMacro[]) => TextMacro[]): void =>
    store.commit((d) => {
      d.settings.textMacros = fn((d.settings.textMacros ?? []).map((m) => ({ ...m })));
      if (!d.settings.textMacros.length) delete d.settings.textMacros;
    });
  const run = async (fn: () => Promise<void>): Promise<void> => {
    if (busy) return;
    busy = true;
    try {
      await fn();
    } finally {
      busy = false;
      refresh();
    }
  };

  const userPanel = (el: HTMLElement): void => {
    const list = userMacros(store.data.settings);
    if (!list.some((m) => m.name === selected)) selected = list[0]?.name ?? '';
    const cur = list.find((m) => m.name === selected);
    const wrap = h('div', 'anno-macros');
    const table = h('table', 'anno-table anno-macro-list');
    const head = h('tr');
    head.append(h('th', undefined, 'User Defined Macros'));
    table.append(head);
    if (!list.length) {
      const tr = h('tr');
      tr.append(h('td', 'anno-empty', 'No macros yet: click New.'));
      table.append(tr);
    }
    for (const m of list) {
      const tr = h('tr', m.name === selected ? 'sel' : undefined);
      tr.append(h('td', undefined, m.name));
      tr.tabIndex = 0;
      tr.addEventListener('click', () => {
        selected = m.name;
        refresh();
      });
      tr.addEventListener('dblclick', () => void editSelected());
      table.append(tr);
    }
    const side = h('div', 'anno-macro-side');
    const valueBox = (label: string, text: string): HTMLElement => {
      const box = h('div', 'anno-macro-value');
      box.append(h('div', 'anno-macro-label', label));
      const ta = h('textarea', 'fld-input anno-text-entry');
      ta.readOnly = true;
      ta.rows = 4;
      ta.value = text;
      box.append(ta);
      return box;
    };
    side.append(valueBox('Macro Value', cur?.value ?? ''), valueBox('Expanded Macro Value', cur ? expandMacros(`%${cur.name}%`, app.levelId, store.data.settings) : ''));
    const buttons = h('div', 'anno-macro-buttons');
    const btn = (label: string, enabled: boolean, fn: () => void): void => {
      const b = dialogButton(label, fn);
      b.disabled = !enabled;
      buttons.append(b);
    };
    btn('Edit…', !!cur, () => void editSelected());
    btn('New…', true, () =>
      void run(async () => {
        const names = userMacros(store.data.settings).map((m) => m.name);
        let n = 1;
        while (names.includes(`macro_${n}`)) n++;
        const m = await editMacro(app, { name: `macro_${n}`, value: '' }, names, 'New Text Macro');
        if (!m) return;
        setMacros((l) => [...l, m]);
        selected = m.name;
      }),
    );
    btn('Copy…', !!cur, () =>
      void run(async () => {
        if (!cur) return;
        const names = userMacros(store.data.settings).map((m) => m.name);
        let n = 2;
        while (names.includes(`${cur.name}_${n}`)) n++;
        const m = await editMacro(app, { name: `${cur.name}_${n}`, value: cur.value }, names, 'Copy Text Macro');
        if (!m) return;
        setMacros((l) => [...l, m]);
        selected = m.name;
      }),
    );
    btn('Delete', !!cur, () => {
      if (!cur) return;
      setMacros((l) => l.filter((m) => m.name !== cur.name));
      selected = '';
      refresh();
    });
    side.append(buttons);
    wrap.append(table, side);
    el.append(wrap);
  };

  const editSelected = (): Promise<void> =>
    run(async () => {
      const cur = userMacros(store.data.settings).find((m) => m.name === selected);
      if (!cur) return;
      const names = userMacros(store.data.settings)
        .map((m) => m.name)
        .filter((n) => n !== cur.name);
      const m = await editMacro(app, cur, names, 'Edit Text Macro');
      if (!m) return;
      setMacros((l) => l.map((x) => (x.name === cur.name ? m : x)));
      // Text using the old name follows a rename.
      if (m.name !== cur.name) {
        const from = `%${cur.name}%`;
        const to = `%${m.name}%`;
        store.commit((d) => {
          for (const a of d.annotations ?? []) {
            const x = a as { text?: string; lower?: string };
            if (typeof x.text === 'string' && x.text.includes(from)) x.text = x.text.split(from).join(to);
            if (typeof x.lower === 'string' && x.lower.includes(from)) x.lower = x.lower.split(from).join(to);
          }
          for (const t of d.settings.textMacros ?? []) if (t.value.includes(from)) t.value = t.value.split(from).join(to);
        });
      }
      selected = m.name;
    });

  const globalPanel = (el: HTMLElement): void => {
    const table = h('table', 'anno-table');
    const head = h('tr');
    for (const t of ['Macro', 'Description', 'Value Now']) head.append(h('th', undefined, t));
    table.append(head);
    for (const g of GLOBAL_MACROS) {
      const tr = h('tr');
      tr.append(h('td', undefined, `%${g.name}%`), h('td', undefined, `${g.group}: ${g.label}`), h('td', undefined, g.value(app.levelId)));
      table.append(tr);
    }
    el.append(table);
  };

  return new Promise((resolve) => {
    let done = false;
    const finish = (ok: boolean): void => {
      if (done) return;
      if (busy) return;
      done = true;
      open = false;
      dlg?.close();
      unsubscribe();
      if (ok) store.commitTransaction();
      else store.rollbackTransaction();
      app.editor.requestDraw();
      resolve();
    };
    dlg = new PaneledDialog({
      title: 'Text Macro Management',
      key: 'annotations:text-macros',
      className: 'anno-macro-dialog',
      width: 680,
      height: 460,
      numberStyle: false,
      panels: () => [
        { name: 'User Defined', render: userPanel },
        { name: 'Global', render: globalPanel },
      ],
      onOk: () => finish(true),
      onCancel: () => finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: 'Help: Text Macro Management',
          body: 'Text macros insert text that stays up to date. Type %name% in a text, callout, marker or note (or use Insert Macro in its specification dialog).\n\nUser Defined macros are named pieces of text saved with the plan; Global macros give the date and time, the plan file and floor names, and special characters.\n\nOK keeps your changes as one undo step; Cancel discards them.',
        }),
    });
    const unsubscribe = store.onChange(() => !done && refresh());
  });
}

registerCommand({
  id: 'annotate.textMacros',
  label: 'Text Macro Management…',
  menu: 'Annotate/Text',
  order: 61,
  description: 'Create and edit text macros: named text that shows wherever %name% is typed in text, callouts, markers and notes.',
  run: (app) => void openTextMacroManagement(app),
});
