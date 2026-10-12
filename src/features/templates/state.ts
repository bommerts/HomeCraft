// Shared state of the templates feature: the user's template library, the
// template choices (built-in and the user's), the New Plans preferences
// (unit system and default template per system) and creating plans.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import { BLANK_TEMPLATE, BUILTIN_TEMPLATES, builtinTemplate, type TemplateUnits } from './builtins';
import { isMetricUnit, PLAN_UNITS_LABEL, type PlanUnits } from './plan-units';
import { applyDefaults, loadMyDefaults, planFromTemplate, TemplateLibrary, type UserTemplate } from './storage';

/** The user's templates (IndexedDB). */
export const library = new TemplateLibrary();

/** A template choice: built-in or the user's. */
export interface Choice {
  id: string;
  name: string;
  description: string;
  units: TemplateUnits;
  user?: UserTemplate;
  plan(): PlanData;
}

export function choices(units?: PlanUnits): Choice[] {
  const all: Choice[] = [
    ...BUILTIN_TEMPLATES.map((t) => ({ id: t.id, name: t.name, description: t.description, units: t.units, plan: () => t.build() })),
    ...library.all().map((u) => ({ id: u.id, name: u.name, description: u.description, units: u.units, user: u, plan: () => planFromTemplate(u) })),
  ];
  return units ? all.filter((c) => c.units === units) : all;
}

export function choiceById(id: string): Choice | undefined {
  return choices().find((c) => c.id === id);
}

// ---------------------------------------------------------------------------
// Preferences (Edit > Preferences > New Plans)

interface TemplatePrefs {
  /** Start new plans with My Defaults (when saved for the plan's units). */
  useMyDefaults: boolean;
}

export function tprefs(app: App): TemplatePrefs {
  return { useMyDefaults: true, ...((app.prefs.get('templates') ?? {}) as Partial<TemplatePrefs>) };
}

/** The unit system of new plans (Chief: U.S. Units / Metric Units). */
export function newPlanUnits(app: App): PlanUnits {
  const v = app.prefs.get('newPlanUnits');
  if (v === 'metric' || v === 'imperial') return v;
  return isMetricUnit(app.prefs.get('units')) ? 'metric' : 'imperial';
}

const TEMPLATE_PREF: Record<PlanUnits, string> = { imperial: 'defaultTemplate', metric: 'defaultMetricTemplate' };

/** The template File > New Plan uses for a unit system (falls back to that system's blank template). */
export function defaultTemplateId(app: App, units: PlanUnits = newPlanUnits(app)): string {
  const id = String(app.prefs.get(TEMPLATE_PREF[units]) || '');
  const c = id ? choiceById(id) : undefined;
  if (c && c.units === units) return c.id;
  // A user template still loading from IndexedDB keeps its place.
  if (id.startsWith('user:') && !library.all().length) return id;
  return BLANK_TEMPLATE[units];
}

export function setDefaultTemplate(app: App, units: PlanUnits, id: string): void {
  app.prefs.set(TEMPLATE_PREF[units], id);
}

/** Is this template File > New Plan's template for its unit system? */
export const isDefaultTemplate = (app: App, c: Pick<Choice, 'id' | 'units'>): boolean => defaultTemplateId(app, c.units) === c.id;

/** Move preferences from older versions (one default template, global units). */
export function migratePrefs(app: App): void {
  if (app.prefs.get('newPlanUnits') === undefined) app.prefs.set('newPlanUnits', isMetricUnit(app.prefs.get('units')) ? 'metric' : 'imperial');
  const old = String(app.prefs.get('defaultTemplate') || '');
  if (builtinTemplate(old)?.units === 'metric') {
    if (!app.prefs.get('defaultMetricTemplate')) app.prefs.set('defaultMetricTemplate', old);
    app.prefs.set('defaultTemplate', BLANK_TEMPLATE.imperial);
  }
}

export const unitsLabel = (u: PlanUnits): string => PLAN_UNITS_LABEL[u];

// ---------------------------------------------------------------------------
// Creating plans

/** Load a new plan from a template (and My Defaults for its units). */
export async function createFrom(app: App, c: Choice, useMine: boolean): Promise<boolean> {
  const plan = c.plan();
  plan.units = c.units;
  const mine = useMine ? loadMyDefaults(c.units) : null;
  if (mine) applyDefaults(plan, mine);
  return app.loadPlan(plan);
}

/** File › New Plan: the default template of the New Plans unit system. */
export async function newPlan(app: App): Promise<void> {
  await library.ready();
  const units = newPlanUnits(app);
  const c = choiceById(defaultTemplateId(app, units)) ?? choiceById(BLANK_TEMPLATE[units])!;
  await createFrom(app, c, tprefs(app).useMyDefaults);
}

export const fmtDate = (iso: string): string => {
  const t = Date.parse(iso);
  return Number.isFinite(t) ? new Date(t).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '';
};

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export const TEMPLATE_FILTERS = [
  { name: 'Open 3D House Designer template or plan', extensions: ['house'] },
  { name: 'JSON', extensions: ['json'] },
];

export const errorText = (err: unknown): string => (err instanceof Error ? err.message : String(err));
