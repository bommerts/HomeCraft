// The material painter's settings: active material, scope, matching, what a
// room click paints in the plan, and recently used materials. Saved in the
// user's preferences (not the plan) under the 'materials' key.

import type { App } from '../../core/app';
import type { Scope } from './painter-core';

export interface PainterState {
  /** Material the painter applies; null = "Default" (removes painted overrides). */
  material: string | null;
  scope: Scope;
  /** Object and Room scopes only repaint surfaces showing the clicked material. */
  match: boolean;
  /** What clicking inside a room in the plan paints. */
  roomSlot: 'floor' | 'ceiling';
  /** Most recently used materials, newest first. */
  recent: string[];
}

export const painter: PainterState = {
  material: 'paint-white',
  scope: 'component',
  match: true,
  roomSlot: 'floor',
  recent: [],
};

const listeners: (() => void)[] = [];

export function onPainterChange(fn: () => void): void {
  listeners.push(fn);
}

let saveTimer = 0;

/** Notify listeners and save the settings (debounced). */
export function painterChanged(app: App): void {
  for (const fn of listeners) {
    try {
      fn();
    } catch (err) {
      console.error(err);
    }
  }
  window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    const { material, scope, match, roomSlot, recent } = painter;
    app.prefs.set('materials', { material, scope, match, roomSlot, recent });
  }, 600);
}

const SCOPE_IDS: Scope[] = ['component', 'object', 'room', 'floor', 'plan'];

export function loadPainterPrefs(app: App): void {
  const raw = app.prefs.get('materials') as Partial<PainterState> | undefined;
  if (!raw || typeof raw !== 'object') return;
  if (raw.material === null || typeof raw.material === 'string') painter.material = raw.material;
  if (raw.scope && SCOPE_IDS.includes(raw.scope)) painter.scope = raw.scope;
  if (typeof raw.match === 'boolean') painter.match = raw.match;
  if (raw.roomSlot === 'floor' || raw.roomSlot === 'ceiling') painter.roomSlot = raw.roomSlot;
  if (Array.isArray(raw.recent)) painter.recent = raw.recent.filter((x): x is string => typeof x === 'string').slice(0, 12);
}

/** Make a material the painter's active one (and remember it as recent). */
export function setActiveMaterial(app: App, id: string | null): void {
  painter.material = id;
  if (id) painter.recent = [id, ...painter.recent.filter((x) => x !== id)].slice(0, 12);
  painterChanged(app);
}

export function setScope(app: App, scope: Scope): void {
  painter.scope = scope;
  painterChanged(app);
}
