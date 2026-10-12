// Default Settings > Doors and Windows: one paneled defaults dialog per
// door and window type, built from the Specification dialog's panels [M
// p.571: "The Door Defaults dialogs look nearly the same as the Door
// Specification dialog"]. Double-clicking a Build tool's button opens its
// type's defaults (Hinged and Sliding Door: Default Settings at Interior and
// Exterior).

import type { App } from '../../core/app';
import { registerDefaultsSection, type Field } from '../../core/registry';
import { openDefaults, openDefaultsSections } from '../../core/ui/defaults-dialog';
import { TYPES, type DefaultsKey } from './defaults';
import { defaultsTarget, PANEL_ORDER, specGroups } from './props';

/** Default Settings section id of a type ('doors' and 'windows' keep the core ids). */
export function sectionId(key: DefaultsKey): string {
  if (key === 'door-interior') return 'doors';
  if (key === 'window') return 'windows';
  return `${key.startsWith('door') || TYPES.find((t) => t.key === key)?.group === 'Doors' ? 'doors' : 'windows'}.${key}`;
}

/** The defaults dialog's panels for a type. */
export function defaultsPanels(app: App, key: DefaultsKey): { name: string; groups: { title?: string; fields: Field[] }[] }[] {
  const groups = specGroups(defaultsTarget(app, key));
  const panels = new Map<string, { title?: string; fields: Field[] }[]>();
  for (const g of groups) {
    const list = panels.get(g.panel) ?? [];
    list.push({ title: g.title, fields: g.fields });
    panels.set(g.panel, list);
  }
  return [...panels.entries()].sort((a, b) => PANEL_ORDER.indexOf(a[0]) - PANEL_ORDER.indexOf(b[0])).map(([name, gs]) => ({ name, groups: gs }));
}

TYPES.forEach((t, i) => {
  registerDefaultsSection({
    id: sectionId(t.key),
    title: `${t.label} Defaults`,
    order: (t.group === 'Doors' ? 20 : 30) + i * 0.01,
    path: [t.group, t.label],
    keywords: [t.label.toLowerCase(), t.group === 'Doors' ? 'door' : 'window', 'opening', 'casing', 'lites', 'hardware'],
    fields: (app) => defaultsPanels(app, t.key).flatMap((p) => p.groups.flatMap((g) => g.fields)),
    panels: (app) => defaultsPanels(app, t.key),
  });
});

/**
 * Open a type's defaults dialog; for several (Hinged Door: Interior and
 * Exterior Door), Default Settings with the first selected, where Chief's
 * Door Defaults are chosen [M p.571].
 */
export function openTypeDefaults(app: App, keys: DefaultsKey[]): void {
  if (keys.length > 1) openDefaults(sectionId(keys[0]), app);
  else if (keys.length === 1) void openDefaultsSections(app, [sectionId(keys[0])]);
}
