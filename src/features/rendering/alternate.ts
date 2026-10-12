// Alternate Rendering Technique (Chief Architect [M p.1152, p.253]): every
// camera tool except the overviews creates its view with the primary
// Rendering Technique on a left-click + drag, and with the Alternate
// Rendering Technique on a right-click + drag. Both are set per kind of view
// in Default Settings > Rendering Techniques.
//
// The plan editor gives drawing tools only the left button (a right click
// opens the contextual menu), so once a right press with a camera tool
// active turns into a drag, it is relayed to the tool as a left-button drag
// and the camera it creates gets the Alternate technique. A right click
// without dragging still opens the contextual menu.

import type { App } from '../../core/app';
import type { RenderingController } from './controller';
import { techniqueDefaultsOf, type TechniqueDefaults } from './settings';

/** Camera tools (features/cameras/tools.ts) and the Alternate default they use. */
export const ALTERNATE_TOOLS: Record<string, keyof TechniqueDefaults> = {
  camera: 'cameraAlt',
  section: 'elevationAlt',
  'wall-elevation': 'elevationAlt',
};

/** Screen pixels a right press must move before it is a drag. */
const DRAG_PX = 4;

/** The cameras a gesture created: ids in `after` that were not in `before`. */
export function newCameraIds(before: ReadonlySet<string>, after: readonly { id: string }[]): string[] {
  return after.filter((c) => !before.has(c.id)).map((c) => c.id);
}

interface Gesture {
  key: keyof TechniqueDefaults;
  before: Set<string>;
  down: PointerEventInit;
  started: boolean;
}

function init(e: PointerEvent, buttons: number): PointerEventInit {
  return {
    bubbles: true,
    cancelable: true,
    composed: true,
    clientX: e.clientX,
    clientY: e.clientY,
    screenX: e.screenX,
    screenY: e.screenY,
    pointerId: e.pointerId,
    pointerType: e.pointerType,
    isPrimary: e.isPrimary,
    button: 0,
    buttons,
    shiftKey: e.shiftKey,
    ctrlKey: e.ctrlKey,
    altKey: e.altKey,
    metaKey: e.metaKey,
  };
}

export function installAlternateCameras(app: App, rc: RenderingController): void {
  const canvas = app.editor?.canvas as HTMLCanvasElement | undefined;
  const host = canvas?.parentElement;
  if (!canvas || !host) return;
  const relayed = new WeakSet<Event>();
  let gesture: Gesture | null = null;

  const relay = (type: 'pointerdown' | 'pointerup', at: PointerEventInit): void => {
    const ev = new PointerEvent(type, at);
    relayed.add(ev);
    canvas.dispatchEvent(ev);
  };

  // Capture on the canvas's parent: these run before the editor's own listeners on the canvas.
  host.addEventListener(
    'pointerdown',
    (e) => {
      if (relayed.has(e) || e.target !== canvas || e.button !== 2) return;
      const key = ALTERNATE_TOOLS[app.editor.tool];
      gesture = key ? { key, before: new Set((app.store.data.cameras ?? []).map((c) => c.id)), down: init(e, 1), started: false } : null;
    },
    true,
  );
  host.addEventListener(
    'pointermove',
    (e) => {
      const g = gesture;
      if (!g || g.started || relayed.has(e) || e.pointerId !== g.down.pointerId) return;
      if (Math.hypot(e.clientX - (g.down.clientX ?? 0), e.clientY - (g.down.clientY ?? 0)) < DRAG_PX) return;
      // The drag starts where the right button went down.
      g.started = true;
      relay('pointerdown', g.down);
    },
    true,
  );
  const end = (e: PointerEvent): void => {
    const g = gesture;
    if (!g || relayed.has(e) || e.pointerId !== g.down.pointerId) return;
    gesture = null;
    if (!g.started || e.type === 'pointercancel') return;
    relay('pointerup', init(e, 0));
    // The tool committed the camera (and opened its view) synchronously: give it the Alternate technique.
    const alt = techniqueDefaultsOf(app.store.data)[g.key];
    const ids = newCameraIds(g.before, app.store.data.cameras ?? []);
    for (const id of ids) rc.views.patchCamera(id, { technique: alt });
    if (ids.length) rc.syncSettings();
  };
  host.addEventListener('pointerup', (e) => e.button === 2 && end(e), true);
  host.addEventListener('pointercancel', end, true);
}
