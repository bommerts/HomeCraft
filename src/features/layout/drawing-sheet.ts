// View > Drawing Sheet [M p.1431]: the paper of the plan's Drawing Sheet
// Setup drawn on the plan at the drawing scale (a blue sheet outline with its
// printable area), centred on the current floor, so you can see what fits on
// the printed page. On screen only, never printed.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { sheetFrame } from './compose';
import { planSheetSetup } from './dialogs';
import { getLayout } from './state';
import { scaleById, sheetSize } from './paper';

const PREF = 'layoutDrawingSheet';
let on: boolean | null = null;

export function isDrawingSheetOn(app?: App): boolean {
  if (on === null && app) on = app.prefs.get(PREF) === true;
  return !!on;
}

export function toggleDrawingSheet(app: App): void {
  on = !isDrawingSheetOn(app);
  app.prefs.set(PREF, on);
  app.editor.requestDraw();
}

export function drawSheetOutline(app: App, d: DrawingBuilder): void {
  if (!isDrawingSheetOn(app)) return;
  const setup = planSheetSetup(app);
  const { w, h } = sheetSize(setup.paper, setup.orientation);
  const s = scaleById(setup.scale).ratio;
  // Centre the sheet on the current floor's walls (else the whole plan).
  const walls = app.store.wallsOn(app.levelId).length ? app.store.wallsOn(app.levelId) : app.store.data.walls;
  let cx = 0;
  let cy = 0;
  if (walls.length) {
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const wl of walls)
      for (const p of [wl.a, wl.b]) {
        x0 = Math.min(x0, p.x);
        y0 = Math.min(y0, p.y);
        x1 = Math.max(x1, p.x);
        y1 = Math.max(y1, p.y);
      }
    cx = (x0 + x1) / 2;
    cy = (y0 + y1) / 2;
  }
  const W = w / s;
  const H = h / s;
  const ox = cx - W / 2;
  const oy = cy - H / 2;
  const f = sheetFrame(setup.paper, setup.orientation, setup.titleBlock ? getLayout(app).defaults : { ...getLayout(app).defaults, strip: 'none', border: false });
  const blue = '#2f6fd6';
  d.with({ layer: 'drawing-sheet' }, () => {
    d.rect(ox, oy, W, H, { stroke: { color: blue, width: 1.5 } });
    const a = f.drawable;
    d.rect(ox + a.x / s, oy + a.y / s, a.w / s, a.h / s, { stroke: { color: blue, width: 1, dash: [6, 4] } });
    d.text({ x: ox + 4 / s / 16, y: oy - 6 }, `Drawing Sheet: ${setup.paper.toUpperCase()} ${setup.orientation}, ${scaleById(setup.scale).label}`, { px: 11, color: blue, align: 'left', baseline: 'bottom' });
  });
}
