// Plan templates, units of measurement and saved defaults (Chief Architect's
// templates [M p.110–113], Units of Measurement [M p.48], New Plans panel
// [M p.138] and Reset to Defaults [M p.118]):
//
//   File › New Plan                          the template of the New Plans unit system
//   File › Templates › New Plan From Template…   built-in and the user's templates (cards with
//                                            previews), import/export of template files
//   File › Templates › Save as Template…     store the current plan (or just its defaults)
//   File › Templates › Save Defaults as My Defaults
//   File › Import › Import Settings…         settings from another plan
//   Edit › Reset to Defaults…                Chief's object reset (room/wall heights, roof
//                                            directives, dimension text)
//   Default Settings › Plan › Reset Default Settings   factory or My Defaults
//   Default Settings › Dimension › Primary Format      the plan's display units
//   Preferences › New Plans                  U.S. / Metric units, a template for each, My Defaults
//
// Every plan is U.S. Units or Metric (PlanData.units, from its template).

import './templates.css';
import type { App } from '../../core/app';
import { IMPERIAL_GRID, METRIC_GRID } from '../../core/commands';
import { registerCommand, registerDefaultsSection, registerFeature, registerMigration, registerPrefsSection } from '../../core/registry';
import { metricDecimals, setMetricDecimals } from '../../core/units';
import {
  importDefaults,
  myDefaultsFields,
  newPlansFields,
  primaryFormatFields,
  resetObjectsDialog,
  resetSettingsFields,
  saveDefaults,
} from './defaults-ui';
import { newFromTemplate, saveAsTemplate } from './picker';
import { defaultDisplay, isMetricUnit, migrateUnits, normalizeDisplay, planUnitsOf, type UnitDisplay } from './plan-units';
import { library, migratePrefs, newPlan, newPlanUnits } from './state';

export { BUILTIN_TEMPLATES, builtinTemplate } from './builtins';
export { planUnitsOf, type PlanUnits } from './plan-units';

// ---------------------------------------------------------------------------
// Units of each plan

let appRef: App | null = null;

/** Plans saved before plans had units get the New Plans system, and keep the units shown until now. */
registerMigration((d) => {
  const legacy: Partial<UnitDisplay> | undefined = appRef ? { units: appRef.prefs.get('units'), fraction: appRef.prefs.get('fraction') } : undefined;
  migrateUnits(d, appRef ? newPlanUnits(appRef) : 'imperial', legacy);
});

/**
 * Show lengths the way the open plan says (core/units.ts follows the
 * 'units' and 'fraction' preferences, which mirror the open plan).
 */
function applyPlanDisplay(app: App): void {
  const d = app.store.data;
  const disp = normalizeDisplay(d.settings.unitDisplay ?? defaultDisplay(planUnitsOf(d)), planUnitsOf(d));
  const prev = app.prefs.get('units');
  if (prev !== disp.units) {
    // The default snap grid follows the system (1" or 10 mm), as in core's Units preference.
    const grid = Number(app.prefs.get('grid'));
    if (isMetricUnit(disp.units) && !isMetricUnit(prev) && Math.abs(grid - IMPERIAL_GRID) < 1e-6) app.prefs.set('grid', METRIC_GRID);
    else if (!isMetricUnit(disp.units) && isMetricUnit(prev) && Math.abs(grid - METRIC_GRID) < 1e-6) app.prefs.set('grid', IMPERIAL_GRID);
    app.prefs.set('units', disp.units);
  }
  if (app.prefs.get('fraction') !== disp.fraction) app.prefs.set('fraction', disp.fraction);
  if (metricDecimals() !== disp.decimals) {
    setMetricDecimals(disp.decimals);
    app.editor?.invalidate();
    app.ui.refreshPanels();
  }
}

// ---------------------------------------------------------------------------
// Registration

registerCommand({ id: 'templates.new', label: 'New Plan From Template…', menu: 'File', order: 11, run: (app) => newFromTemplate(app) });
registerCommand({ id: 'templates.save', label: 'Save as Template…', menu: 'File', order: 41, run: (app) => saveAsTemplate(app) });
registerCommand({ id: 'templates.saveDefaults', label: 'Save Defaults as My Defaults', menu: 'File', order: 42, run: (app) => saveDefaults(app) });
registerCommand({ id: 'templates.importDefaults', label: 'Import Settings…', menu: 'File/Import', order: 93, run: (app) => importDefaults(app) });
registerCommand({ id: 'templates.resetDefaults', label: 'Reset to Defaults…', menu: 'Edit', order: 94, run: (app) => resetObjectsDialog(app) });

registerDefaultsSection({
  id: 'templates.primaryFormat',
  title: 'Primary Format',
  order: 81,
  path: ['Dimension', 'Primary Format'],
  keywords: ['units', 'metric', 'imperial', 'millimeters', 'feet', 'inches', 'fraction', 'decimal', 'accuracy', 'format'],
  fields: (app) => primaryFormatFields(app),
});

registerDefaultsSection({
  id: 'templates.resetSettings',
  title: 'Reset Default Settings',
  order: 99,
  path: ['Plan', 'Reset Default Settings'],
  keywords: ['reset', 'factory', 'my defaults', 'restore'],
  fields: (app) => resetSettingsFields(app),
});

// Preferences › New Plans: the core "Units" section becomes Chief's New Plans and Layouts group.
registerPrefsSection({
  id: 'core',
  title: 'New Plans and Layouts',
  order: 0,
  path: ['New Plans'],
  keywords: ['units', 'metric', 'imperial', 'template', 'new plan'],
  fields: (app) => newPlansFields(app),
});

registerPrefsSection({
  id: 'templates',
  title: 'My Defaults',
  order: 5,
  path: ['New Plans'],
  keywords: ['defaults', 'my defaults', 'template'],
  fields: (app) => myDefaultsFields(app),
});

registerFeature({
  id: 'templates',
  init(app) {
    appRef = app;
    migratePrefs(app);
    void library.ready();
    // File › New Plan uses the default template (replaces the core command, registered before features load).
    registerCommand({ id: 'file.new', label: 'New Plan', menu: 'File', order: 10, key: 'Ctrl+N', run: (a) => newPlan(a) });
    // The open plan's units decide how lengths are shown.
    const sync = (): void => applyPlanDisplay(app);
    app.store.onLoad(sync);
    app.store.onChange(sync);
    // Something else (Reset Preferences…) changing the mirrored preferences is put right.
    app.prefs.onChange(sync);
  },
});
