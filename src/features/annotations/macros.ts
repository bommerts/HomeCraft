// Text macros (Chief X18 [M p.568, 1449, 1455]): "%name%" in text, rich
// text, callouts, markers, notes and labels shows a value that stays up to
// date. Global macros give the date and time, the plan file and the floor
// name, and special characters; User Defined macros (CAD > Text > Text
// Macro Management) are named pieces of text (Chief's non-evaluated
// macros), which may themselves contain macros. The objects keep the
// macro; only what is drawn is expanded.

import type { PlanSettings } from '../../core/model';

export interface TextMacro {
  name: string;
  value: string;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** User Defined text macros (Text Macro Management). */
    textMacros?: TextMacro[];
  }
}

/** Where the global macros get their values (set by the feature's init; empty in tests). */
export interface MacroEnv {
  settings?: () => PlanSettings | undefined;
  fileName?: () => string;
  levelName?: (levelId: string) => string | undefined;
  now?: () => Date;
}

let env: MacroEnv = {};

export function setMacroEnv(e: MacroEnv): void {
  env = e;
}

export interface GlobalMacro {
  name: string;
  /** Menu group and label (Insert Macro). */
  group: 'Date and Time' | 'File' | 'Special Characters';
  label: string;
  value(levelId?: string): string;
}

const now = (): Date => env.now?.() ?? new Date();

export const GLOBAL_MACROS: GlobalMacro[] = [
  { name: 'date', group: 'Date and Time', label: 'Date', value: () => now().toLocaleDateString() },
  { name: 'date.short', group: 'Date and Time', label: 'Short Date', value: () => now().toLocaleDateString(undefined, { year: '2-digit', month: 'numeric', day: 'numeric' }) },
  { name: 'date.long', group: 'Date and Time', label: 'Long Date', value: () => now().toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' }) },
  { name: 'time', group: 'Date and Time', label: 'Time', value: () => now().toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' }) },
  { name: 'file', group: 'File', label: 'Plan File Name', value: () => env.fileName?.() ?? '' },
  { name: 'floor_name', group: 'File', label: 'Floor Name', value: (levelId) => (levelId ? env.levelName?.(levelId) ?? '' : '') },
  { name: 'degree', group: 'Special Characters', label: 'Degree (°)', value: () => '°' },
  { name: 'plus_minus', group: 'Special Characters', label: 'Plus/Minus (±)', value: () => '±' },
  { name: 'diameter', group: 'Special Characters', label: 'Diameter (⌀)', value: () => '⌀' },
  { name: 'centerline', group: 'Special Characters', label: 'Centerline (℄)', value: () => '℄' },
  { name: 'squared', group: 'Special Characters', label: 'Squared (²)', value: () => '²' },
];

const MACRO = /%([A-Za-z_][\w.]*)%/g;

/** A valid macro name: letters, digits, "_" and "." (not starting with a digit). */
export function validMacroName(name: string): boolean {
  return /^[A-Za-z_][\w.]*$/.test(name);
}

/** The user-defined macros of a plan, alphabetical. */
export function userMacros(s: PlanSettings | undefined): TextMacro[] {
  return [...(s?.textMacros ?? [])].sort((a, b) => a.name.localeCompare(b.name));
}

/**
 * Expand the macros in a text: user-defined ones (which may contain other
 * macros, up to a few levels) and global ones. Unknown names stay as typed.
 */
export function expandMacros(text: string, levelId?: string, settings: PlanSettings | undefined = env.settings?.(), depth = 0): string {
  if (!text || !text.includes('%')) return text;
  return text.replace(MACRO, (m, name: string) => {
    const user = settings?.textMacros?.find((x) => x.name === name);
    if (user) return depth < 4 ? expandMacros(user.value, levelId, settings, depth + 1) : user.value;
    const g = GLOBAL_MACROS.find((x) => x.name === name);
    return g ? g.value(levelId) : m;
  });
}
