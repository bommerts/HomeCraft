// Plant growth over time (pure): plants grow quickly when young and slow as
// they approach their mature size, which they reach after `years` years.

import type { Species } from './species';

/** Years shown for new plants until the user picks another age (Site > Plants > Plant Growth). */
export const DEFAULT_AGE = 5;
export const MAX_AGE = 20;

const K = 2.5;

/** Fraction (0..1) of the way from planting size to mature size after `age` years. */
export function growthFraction(age: number, years: number): number {
  if (!(age > 0)) return 0;
  if (!(years > 0)) return 1;
  const t = Math.min(age / years, 1);
  return (1 - Math.exp(-K * t)) / (1 - Math.exp(-K));
}

/** Height and spread of a species at an age in years. */
export function plantSize(s: Pick<Species, 'height' | 'spread' | 'start' | 'years'>, age: number): { height: number; spread: number } {
  const f = growthFraction(age, s.years);
  return {
    height: s.start.height + (s.height - s.start.height) * f,
    spread: s.start.spread + (s.spread - s.start.spread) * f,
  };
}

/** Clamp and round an age to whole years in 0..MAX_AGE. */
export function clampAge(age: unknown): number {
  const n = Number(age);
  return Number.isFinite(n) ? Math.max(0, Math.min(MAX_AGE, Math.round(n))) : DEFAULT_AGE;
}
