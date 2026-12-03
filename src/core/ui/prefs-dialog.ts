// The Preferences dialog, Chief style (docs/UI-REFERENCE.md §8.4, [M p.123–155]):
// Chief's 25 panels in the list on the left (those we have nothing for are
// greyed), our registerPrefsSection sections as group boxes in their panel,
// OK / Cancel / Help. Preferences are global (not saved with a plan) and
// show at once; Cancel puts back what was changed.
//
// Contract (§11.2): openPreferences(panel?).

import { getApp, type App } from '../app';
import { prefsSections } from '../registry';
import { PaneledDialog, type PanelDef } from './paneled';
import { groupPrefs } from './settings-trees';

let open = false;

export function openPreferences(panel?: string, app: App = getApp()): void {
  if (open) return;
  open = true;
  const data = app.prefs.data as Record<string, unknown>;
  const before = new Map(Object.entries(data).map(([k, v]) => [k, JSON.stringify(v)]));
  let done = false;
  let unsubPrefs: (() => void) | void = undefined;
  let dlg: PaneledDialog | null = null;
  const finish = (ok: boolean): void => {
    if (done) return;
    done = true;
    open = false;
    unsubPrefs?.();
    dlg?.close();
    if (ok) return;
    // Cancel: restore every preference that changed (units, grid, feature settings...).
    for (const [k, v] of Object.entries(data)) {
      const old = before.get(k);
      // A preference that had no stored value (still at its default) goes back to having none.
      if (old === undefined) {
        if (v !== undefined) app.prefs.set(k, undefined);
        continue;
      }
      if (JSON.stringify(v) !== old) app.prefs.set(k, JSON.parse(old));
    }
  };
  const panels = (): PanelDef[] =>
    groupPrefs(prefsSections.sorted()).map((p) => ({
      name: p.name,
      disabled: !p.live,
      groups: p.sections.map((s) => {
        let fields: ReturnType<typeof s.fields> = [];
        try {
          fields = s.fields(app);
        } catch (err) {
          console.error(`Preferences "${s.id}" failed`, err);
        }
        return { title: s.title, fields };
      }),
      note: p.live && !p.sections.length ? 'There are no settings in this panel yet.' : undefined,
    }));
  try {
    dlg = new PaneledDialog({
      title: 'Preferences',
      key: 'preferences',
      className: 'prefs-dialog',
      width: 720,
      height: 640,
      numberStyle: false,
      initialPanel: panel,
      panels,
      onOk: () => finish(true),
      onCancel: () => finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: 'Help: Preferences',
          width: '480px',
          body: 'Preferences are your own settings for the program; they are not saved in plans. Choose a panel on the left (Ctrl+Tab moves to the next one). Greyed panels have no settings in this version.\n\nChanges show at once. OK keeps them; Cancel restores the preferences as they were when the dialog opened.',
        }),
    });
    unsubPrefs = app.prefs.onChange(() => !done && dlg?.refresh());
  } catch (err) {
    open = false;
    done = true;
    unsubPrefs?.();
    dlg?.close();
    throw err;
  }
}
