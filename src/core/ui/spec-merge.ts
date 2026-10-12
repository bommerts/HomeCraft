// The settings a Specification dialog shows: every registerProps section of
// an object, with the provider that made it; and, for several selected
// objects, only the settings they have in common, with "No Change" where
// their values differ [M p.22]. No DOM (fields only get marked).

import type { App } from '../app';
import type { EntityRef } from '../drawing';
import { propsProviders, type Field, type PropSection } from '../registry';
import { commonValue, MIXED } from './field-math';
import { markNoChange } from './fields';
import type { SectionInfo } from './spec-panels';

/** A property section plus the registerProps provider that made it. */
export interface SourcedSection extends PropSection, SectionInfo {}

/** All property sections for one entity, with their providers (display order). */
export function collectSections(app: App, ref: EntityRef): SourcedSection[] {
  const out: SourcedSection[] = [];
  const providers = propsProviders
    .all()
    .filter((p) => p.type === ref.type || p.type === '*')
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  for (const p of providers) {
    try {
      const s = p.sections(app, ref);
      if (!s) continue;
      for (const sec of Array.isArray(s) ? s : [s]) out.push({ ...sec, provider: p.id });
    } catch (err) {
      console.error(`Props "${p.id}" failed`, err);
    }
  }
  return out;
}

/** Fields keyed by kind, label and occurrence ("length|Height|0"). */
function keyedFields(fields: Field[]): Map<string, Field> {
  const seen = new Map<string, number>();
  const out = new Map<string, Field>();
  for (const f of fields) {
    const base = `${f.kind}|${'label' in f ? f.label ?? '' : ''}`;
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    out.set(`${base}|${n}`, f);
  }
  return out;
}

/** One field standing for the same field of every object (null if it can't be shared). */
export function mergeField(fields: Field[]): Field | null {
  const f0 = fields[0];
  if (fields.length === 1) return f0;
  switch (f0.kind) {
    case 'custom':
      // A custom widget is bound to one object.
      return null;
    case 'button':
      return { ...f0, run: () => fields.forEach((f) => (f as typeof f0).run()) };
    case 'info': {
      const v = commonValue(fields.map((f) => (f as typeof f0).value));
      return { ...f0, value: v === MIXED ? 'Multiple Values' : v };
    }
    default: {
      const v = commonValue(fields.map((f) => (f as { value: unknown }).value));
      const merged = {
        ...f0,
        value: v === MIXED ? (f0 as { value: unknown }).value : v,
        set: (val: never) => {
          for (const f of fields) (f as { set(x: never): void }).set(val);
        },
      } as Field;
      if (f0.kind === 'select') {
        // Only options every object offers.
        const sets = fields.map((f) => new Set((f as typeof f0).options.map((o) => o.value)));
        (merged as typeof f0).options = f0.options.filter((o) => sets.every((s) => s.has(o.value)));
      }
      return v === MIXED ? markNoChange(merged) : merged;
    }
  }
}

/**
 * Sections every object has (matched by provider and title; an object's own
 * first section, titled after the object, is matched by position), holding
 * the fields every object has.
 */
export function mergeSections(lists: SourcedSection[][]): SourcedSection[] {
  if (lists.length === 1) return lists[0];
  const key = (s: SourcedSection, list: SourcedSection[]): string =>
    list.filter((x) => x.provider === s.provider).indexOf(s) === 0 ? `${s.provider}#0` : `${s.provider}|${s.title}`;
  const maps = lists.map((list) => new Map(list.map((s) => [key(s, list), s])));
  const out: SourcedSection[] = [];
  for (const s of lists[0]) {
    const k = key(s, lists[0]);
    const all = maps.map((m) => m.get(k));
    if (all.some((x) => !x)) continue;
    const fieldMaps = all.map((x) => keyedFields(x!.fields));
    const fields: Field[] = [];
    for (const [fk] of fieldMaps[0]) {
      const fs = fieldMaps.map((m) => m.get(fk));
      if (fs.some((x) => !x)) continue;
      const merged = mergeField(fs as Field[]);
      if (merged) fields.push(merged);
    }
    if (fields.some((f) => f.kind !== 'info' && f.kind !== 'button')) out.push({ ...s, fields });
  }
  return out;
}
