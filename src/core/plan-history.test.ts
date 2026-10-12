// Action History step names: a command names only the steps it records
// itself (synchronously, or after waiting for its dialog), never the next
// edit made with a tool; Edit Toolbar buttons name their steps; a workspace
// view in front names its own edits.

import { describe, expect, it } from 'vitest';
import type { App } from './app';
import { editTools, registerEditTool, runEditTool } from './edit-tools';
import { emptyPlan, PlanStore } from './model';
import { installPlanHistory } from './plan-history';
import { commands, registerCommand, registerWorkspaceView } from './registry';

function fakeApp(): { app: App; setTool: (id: string) => void } {
  const store = new PlanStore();
  store.load(emptyPlan());
  const toolListeners: (() => void)[] = [];
  const app = {
    store,
    tool: 'select',
    selection: [],
    layout: 'plan',
    prefs: { get: () => undefined, onChange: () => {} },
    ui: { toast: () => {} },
    runCommand(id: string): void | Promise<void> {
      return commands.get(id)?.run(app as unknown as App);
    },
  };
  installPlanHistory(app as unknown as App, { onToolChange: (fn) => toolListeners.push(fn) });
  return {
    app: app as unknown as App,
    setTool: (id) => {
      app.tool = id;
      for (const fn of toolListeners) fn();
    },
  };
}

const last = (app: App): string | undefined => app.store.history().undo.slice(-1)[0]?.label;
const bump = (app: App): void => app.store.commit((d) => (d.settings.northAngle += 1));

describe('Action History step names', () => {
  const { app, setTool } = fakeApp();
  let release: () => void = () => {};
  registerCommand({ id: 'test.sync', label: 'Down One Floor', menu: 'Test', run: (a) => void a.store.commit((d) => (d.levels[0].name = 'Down')) });
  registerCommand({ id: 'test.nothing', label: 'Fit Plan to Window', menu: 'Test', run: () => {} });
  registerCommand({
    id: 'test.async',
    label: 'Delete Wiring…',
    menu: 'Test',
    run: async (a) => {
      await new Promise<void>((r) => (release = r));
      bump(a);
    },
  });

  it('names a command’s own steps, not the next edit', () => {
    app.runCommand('test.sync');
    expect(last(app)).toBe('Down One Floor');
    app.runCommand('test.nothing');
    bump(app);
    expect(last(app)).toBe('Edit');
  });

  it('names the step a command records after waiting for its dialog', async () => {
    const p = app.runCommand('test.async');
    release();
    await p;
    expect(last(app)).toBe('Delete Wiring');
    bump(app);
    expect(last(app)).toBe('Edit');
  });

  it('lets a tool picked while a command waits name its own steps', () => {
    void app.runCommand('test.async');
    setTool('wall');
    bump(app);
    expect(last(app)).toBe('Edit');
    setTool('select');
    release();
  });

  it('names Edit Toolbar steps after the button', () => {
    registerEditTool({ id: 'test.editTool', label: 'Auto Stairwell', types: ['stair'], run: (a) => bump(a) });
    runEditTool(app, editTools.get('test.editTool')!, [{ type: 'stair', id: 's1' }]);
    expect(last(app)).toBe('Auto Stairwell');
  });

  it('names edits made in a workspace view after the view', () => {
    registerWorkspaceView({ id: 'test-layout', label: 'Layout', mount: () => {} });
    (app as unknown as { layout: string }).layout = 'test-layout';
    bump(app);
    expect(last(app)).toBe('Edit Layout');
    (app as unknown as { layout: string }).layout = 'plan';
  });
});
