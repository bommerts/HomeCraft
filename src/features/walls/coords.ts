// Chief's Enter Coordinates dialog [M p.196]: while dragging out a wall (or
// another line-based object), Tab or Enter opens it. The Start Location is
// shown; the New Location (the end point) is given as Absolute coordinates,
// Relative to Start, or Polar (Distance and Angle from the start). The last
// method used is remembered. Angles are measured counter-clockwise from
// screen right (east), like the Tape Measure; X and Y are plan coordinates
// as the status bar shows them (Y runs down the screen).

import type { App } from '../../core/app';
import { dist, type Vec2 } from '../../core/geometry';
import type { Field } from '../../core/registry';
import { formatLength } from '../../core/units';

export type CoordMode = 'absolute' | 'relative' | 'polar';

export interface CoordInput {
  mode: CoordMode;
  x: number;
  y: number;
  distance: number;
  /** Degrees, counter-clockwise from east on screen. */
  angle: number;
}

const PREF = 'walls.enterCoordinates';

/** Screen angle (degrees CCW from east, 0..360) of the direction a -> b. */
export function screenAngle(a: Vec2, b: Vec2): number {
  const deg = (Math.atan2(-(b.y - a.y), b.x - a.x) * 180) / Math.PI;
  return Math.round(((deg % 360) + 360) % 360 * 1000) / 1000;
}

/** The point at `distance` from `from` in screen direction `angle` (degrees CCW from east). */
export function polarPoint(from: Vec2, distance: number, angle: number): Vec2 {
  const r = (angle * Math.PI) / 180;
  const round = (x: number): number => Math.round(x * 1000) / 1000;
  return { x: round(from.x + distance * Math.cos(r)), y: round(from.y - distance * Math.sin(r)) };
}

/** The new location for an input relative to `start`. */
export function coordTarget(start: Vec2, c: CoordInput): Vec2 {
  if (c.mode === 'polar') return polarPoint(start, c.distance, c.angle);
  if (c.mode === 'relative') return { x: start.x + c.x, y: start.y + c.y };
  return { x: c.x, y: c.y };
}

/** Fill an input's fields from a location (so switching methods keeps the same point). */
export function coordInputFor(start: Vec2, end: Vec2, mode: CoordMode): CoordInput {
  const r3 = (x: number): number => Math.round(x * 1000) / 1000;
  return {
    mode,
    x: r3(mode === 'relative' ? end.x - start.x : end.x),
    y: r3(mode === 'relative' ? end.y - start.y : end.y),
    distance: r3(dist(start, end)),
    angle: screenAngle(start, end),
  };
}

let open = false;

/**
 * Show the Enter Coordinates dialog for a line from `start`, currently
 * dragged to `current`. Resolves with the new end point, or null (Cancel).
 */
export function enterCoordinates(app: App, start: Vec2, current: Vec2, opts: { title?: string } = {}): Promise<Vec2 | null> {
  if (open) return Promise.resolve(null);
  open = true;
  const saved = app.prefs.get(PREF);
  const mode: CoordMode = saved === 'absolute' || saved === 'relative' || saved === 'polar' ? saved : 'polar';
  let input = coordInputFor(start, current, mode);
  let fieldsEl: HTMLElement | null = null;
  let endEl: HTMLElement | null = null;
  const showEnd = (): void => {
    if (!endEl) return;
    const at = coordTarget(start, input);
    endEl.textContent = `End point:  X ${formatLength(at.x)}   Y ${formatLength(at.y)}   (length ${formatLength(dist(start, at))})`;
  };
  // Values update the end point read-out only; the fields are rebuilt when the method changes.
  const render = (): void => {
    if (!fieldsEl) return;
    fieldsEl.replaceChildren();
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'New location',
        value: input.mode,
        options: [
          { value: 'absolute', label: 'Absolute' },
          { value: 'relative', label: 'Relative to Start' },
          { value: 'polar', label: 'Polar (Distance and Angle)' },
        ],
        set: (v) => {
          input = coordInputFor(start, coordTarget(start, input), v as CoordMode);
          render();
        },
      },
    ];
    if (input.mode === 'polar') {
      fields.push(
        { kind: 'length', label: 'Distance', value: input.distance, min: 0, set: (v) => ((input.distance = v), showEnd()) },
        { kind: 'angle', label: 'Angle', value: input.angle, set: (v) => ((input.angle = v), showEnd()) },
      );
    } else {
      const rel = input.mode === 'relative';
      fields.push(
        { kind: 'length', label: rel ? 'X (from start)' : 'X position', value: input.x, set: (v) => ((input.x = v), showEnd()) },
        { kind: 'length', label: rel ? 'Y (from start)' : 'Y position', value: input.y, set: (v) => ((input.y = v), showEnd()) },
      );
    }
    app.ui.renderFields(fieldsEl, fields);
    showEnd();
  };
  return app.ui
    .dialog({
      title: opts.title ?? 'Enter Coordinates',
      width: '380px',
      body: (el) => {
        const head = document.createElement('div');
        head.className = 'walls-coords-start';
        head.textContent = `Start location:  X ${formatLength(start.x)}   Y ${formatLength(start.y)}`;
        fieldsEl = document.createElement('div');
        fieldsEl.className = 'walls-coords-fields';
        endEl = document.createElement('div');
        endEl.className = 'walls-coords-end';
        el.append(head, fieldsEl, endEl);
        render();
        // Type the distance (or X) straight away: the first value field takes the focus, selected.
        setTimeout(() => {
          const first = fieldsEl?.querySelector<HTMLInputElement>('input');
          if (!first || !first.isConnected) return;
          first.focus();
          first.select();
        }, 0);
      },
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    })
    .then((r) => {
      open = false;
      app.prefs.set(PREF, input.mode);
      if (r !== 'ok') return null;
      const end = coordTarget(start, input);
      return dist(start, end) > 1e-6 ? end : null;
    });
}

/** Is the Enter Coordinates dialog showing? */
export function coordsOpen(): boolean {
  return open;
}
