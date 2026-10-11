// Sun studies (Chief Architect's stationary "sun study" walkthroughs):
//   day  — the sun from shortly before sunrise to after sunset on one date
//   year — the same clock time on every day of the year (seasonal)
// The animation only drives the sun (SunController.setOverride): the plan is
// not changed, so it can be recorded by a screen/video recorder as-is.

import { addDays, clockSunTimes, dayOfYear, formatDate, isLeapYear, parseDate, type Location, type SunSettings } from './solar';

export type StudyMode = 'day' | 'year';

export interface StudyConfig {
  mode: StudyMode;
  /** Date of a day study. */
  date: string;
  /** Clock time of a year study. */
  minutes: number;
  /** Day: clock minutes per second. Year: days per second. */
  speed: number;
  loop: boolean;
}

export const DAY_SPEEDS = [
  { value: 15, label: '15 min / second' },
  { value: 30, label: '30 min / second' },
  { value: 60, label: '1 hour / second' },
  { value: 120, label: '2 hours / second' },
  { value: 240, label: '4 hours / second' },
];

export const YEAR_SPEEDS = [
  { value: 7, label: '1 week / second' },
  { value: 15, label: '2 weeks / second' },
  { value: 30, label: '1 month / second' },
  { value: 61, label: '2 months / second' },
];

export interface StudyRange {
  /** Day: clock minutes. Year: day index from January 1 (0-based). */
  start: number;
  end: number;
}

/** The span a study animates over. */
export function studyRange(cfg: StudyConfig, sun: Pick<SunSettings, 'utcOffset' | 'dst'>, loc: Location): StudyRange {
  if (cfg.mode === 'year') {
    const y = parseDate(cfg.date)?.y ?? 2026;
    return { start: 0, end: isLeapYear(y) ? 365 : 364 };
  }
  const t = clockSunTimes({ ...sun, date: cfg.date }, loc);
  if (t.sunrise === null || t.sunset === null) return { start: 0, end: 1439 };
  return { start: Math.max(0, Math.floor((t.sunrise - 20) / 5) * 5), end: Math.min(1439, Math.ceil((t.sunset + 20) / 5) * 5) };
}

/** Date and clock time at position `t` of a study. */
export function studyAt(cfg: StudyConfig, t: number): { date: string; minutes: number } {
  if (cfg.mode === 'year') {
    const y = parseDate(cfg.date)?.y ?? 2026;
    const d = addDays({ y, m: 1, d: 1 }, Math.floor(t));
    return { date: formatDate(d), minutes: cfg.minutes };
  }
  return { date: cfg.date, minutes: Math.max(0, Math.min(1439, t)) };
}

/** Advance a study by dt seconds; returns the new position and whether it ended (non-looping). */
export function studyStep(cfg: StudyConfig, range: StudyRange, t: number, dt: number): { t: number; ended: boolean } {
  let next = t + cfg.speed * dt;
  if (next <= range.end) return { t: next, ended: false };
  if (cfg.loop) {
    const span = range.end - range.start;
    next = span > 0 ? range.start + ((next - range.start) % span) : range.start;
    return { t: next, ended: false };
  }
  return { t: range.end, ended: true };
}

/** Day-of-year index (0-based) of a date. */
export function dayIndex(date: string): number {
  const p = parseDate(date);
  return p ? dayOfYear(p) - 1 : 0;
}

/** Whole clock hours between sunrise and sunset (for hourly shadow images). */
export function hourlyTimes(sun: Pick<SunSettings, 'date' | 'utcOffset' | 'dst'>, loc: Location): number[] {
  const t = clockSunTimes(sun, loc);
  const first = t.sunrise === null ? (t.polar === 'day' ? 0 : 12 * 60) : Math.ceil(t.sunrise / 60) * 60;
  const last = t.sunset === null ? (t.polar === 'day' ? 23 * 60 : 12 * 60) : Math.floor(t.sunset / 60) * 60;
  const out: number[] = [];
  for (let m = first; m <= last && m < 1440; m += 60) out.push(m);
  return out;
}

/** Plays a study frame by frame. */
export class StudyPlayer {
  cfg: StudyConfig;
  t = 0;
  playing = false;
  private range: StudyRange = { start: 0, end: 1 };

  constructor(
    cfg: StudyConfig,
    private sunSettings: () => SunSettings,
    private location: () => Location,
    private apply: (frame: { date: string; minutes: number } | null) => void,
    private changed: () => void,
  ) {
    this.cfg = cfg;
    this.reset();
  }

  /** Recompute the span (after changing mode or date) and go to its start. */
  reset(keepPosition = false): void {
    this.range = studyRange(this.cfg, this.sunSettings(), this.location());
    if (!keepPosition) this.t = this.cfg.mode === 'year' ? dayIndex(this.cfg.date) : this.range.start;
    this.t = Math.max(this.range.start, Math.min(this.range.end, this.t));
    this.show();
  }

  get span(): StudyRange {
    return this.range;
  }

  frame(): { date: string; minutes: number } {
    return studyAt(this.cfg, this.t);
  }

  play(): void {
    if (this.t >= this.range.end && !this.cfg.loop) this.t = this.range.start;
    this.playing = true;
    this.changed();
  }

  pause(): void {
    this.playing = false;
    this.changed();
  }

  seek(t: number): void {
    this.t = Math.max(this.range.start, Math.min(this.range.end, t));
    this.show();
  }

  tick(dt: number): void {
    if (!this.playing) return;
    const r = studyStep(this.cfg, this.range, this.t, dt);
    this.t = r.t;
    if (r.ended) this.playing = false;
    this.show();
  }

  private show(): void {
    this.apply(this.frame());
    this.changed();
  }

  stop(): void {
    this.playing = false;
    this.apply(null);
  }
}
