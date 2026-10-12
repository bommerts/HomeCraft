// The "Cameras" side panel: quick views (overviews, elevations), saved
// camera views with thumbnails (go to / rename / update / delete),
// walkthrough paths (play / record) and recording, panorama and VR actions.

import type { App } from '../../core/app';
import { registerSidePanel } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { formatLength } from '../../core/units';
import { camerasOf, findCamera, isSectionView, pathsOf, viewLabel, viewOf } from './data';
import { pathDuration } from './keys';
import { formatDuration, samplePath, uniqueName } from './math';
import { runtime } from './runtime';
import { openCameraSpec } from './spec';

const THUMB_W = 192;
const THUMB_H = 120;

interface Thumb {
  sig: string;
  rev: number;
  url: string;
}

const thumbs = new Map<string, Thumb>();
const queue = new Set<string>();
let timer = 0;
let running = false;

function sigOf(c: SavedCamera): string {
  return JSON.stringify([c.kind, c.view, c.position, c.target, c.fov, c.section, c.showLowerFloors, c.levelId, c.fit]);
}

/** Forget a thumbnail so it is rendered again (after Update). */
export function invalidateThumb(id: string): void {
  thumbs.delete(id);
}

function schedule(app: App, id: string, urgent: boolean): void {
  queue.add(id);
  if (running) return;
  window.clearTimeout(timer);
  timer = window.setTimeout(() => void renderQueue(app), urgent ? 30 : 1500);
}

async function renderQueue(app: App): Promise<void> {
  const views = runtime()?.views;
  if (!views || running) return;
  running = true;
  let changed = false;
  try {
    while (queue.size) {
      const id = queue.values().next().value as string;
      queue.delete(id);
      const c = findCamera(app.store.data, id);
      if (!c) continue;
      const canvas = views.renderImage(c, THUMB_W, THUMB_H);
      if (canvas) {
        thumbs.set(id, { sig: sigOf(c), rev: app.store.revision, url: canvas.toDataURL('image/jpeg', 0.85) });
        changed = true;
      }
      // One thumbnail per frame keeps the UI responsive.
      await new Promise((r) => requestAnimationFrame(() => r(null)));
    }
  } finally {
    running = false;
  }
  if (changed) app.ui.refreshPanels();
}

function thumbFor(app: App, c: SavedCamera): string | null {
  const t = thumbs.get(c.id);
  const sig = sigOf(c);
  if (!t || t.sig !== sig) schedule(app, c.id, true);
  else if (t.rev !== app.store.revision) schedule(app, c.id, false);
  return t?.url ?? null;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, title: string, run: () => void, cls = ''): HTMLButtonElement {
  const b = el('button', cls, label);
  b.type = 'button';
  b.title = title;
  b.addEventListener('click', (e) => {
    e.stopPropagation();
    run();
    b.blur();
  });
  return b;
}

function section(parent: HTMLElement, title: string): HTMLElement {
  const det = el('details', 'prop-section cam-section');
  det.open = true;
  det.append(el('summary', '', title));
  const body = el('div', 'prop-body');
  det.append(body);
  parent.append(det);
  return body;
}

async function rename(app: App, id: string): Promise<void> {
  const c = findCamera(app.store.data, id);
  if (!c) return;
  const name = (await app.ui.prompt('Rename camera view', c.name))?.trim();
  if (!name || name === c.name) return;
  app.store.commit((d) => {
    const cc = findCamera(d, id);
    if (!cc) return;
    cc.name = uniqueName(
      name,
      camerasOf(d)
        .filter((x) => x.id !== id)
        .map((x) => x.name),
    );
  });
}

async function remove(app: App, id: string): Promise<void> {
  const c = findCamera(app.store.data, id);
  if (!c) return;
  if (!(await app.ui.confirm(`Delete the camera view "${c.name}"?`, 'Delete'))) return;
  if (runtime()?.views.isActive(id)) runtime()?.views.exit();
  app.store.commit((d) => {
    d.cameras = camerasOf(d).filter((x) => x.id !== id);
  });
  thumbs.delete(id);
}

function cameraCard(app: App, c: SavedCamera): HTMLElement {
  const rt = runtime();
  const active = !!rt?.views.isActive(c.id);
  const card = el('div', 'cam-card' + (active ? ' active' : ''));
  const thumb = el('button', 'cam-thumb');
  thumb.type = 'button';
  thumb.title = `Open "${c.name}" in 3D`;
  const url = thumbFor(app, c);
  if (url) {
    const img = el('img');
    img.src = url;
    img.alt = '';
    img.draggable = false;
    thumb.append(img);
  } else thumb.append(el('span', 'cam-thumb-wait', '…'));
  const badge = el('span', 'cam-badge', c.kind === 'orthographic' ? 'ORTHO' : 'PERSP');
  thumb.append(badge);
  thumb.addEventListener('click', () => rt?.views.open(c.id));
  const info = el('div', 'cam-info');
  const name = el('div', 'cam-name', c.name);
  name.title = 'Double-click to rename';
  name.addEventListener('dblclick', () => void rename(app, c.id));
  const level = c.levelId ? app.store.level(c.levelId)?.name : undefined;
  const meta = el('div', 'cam-meta', [viewLabel(viewOf(c)), level, c.label ? `“${c.label}”` : ''].filter(Boolean).join(' · '));
  const actions = el('div', 'cam-actions');
  actions.append(
    button(active ? 'Viewing' : 'Open', 'Open this view in 3D', () => rt?.views.open(c.id), active ? 'primary' : ''),
    button(
      'Update',
      'Save the current 3D view into this camera',
      () => {
        rt?.views.updateFromView(c.id);
        thumbs.delete(c.id);
        app.ui.toast(`"${c.name}" updated.`, 'success');
      },
    ),
    button('Edit…', 'Open its specification dialog', () => openCameraSpec(app, c.id)),
    button('Rename', 'Rename this view', () => void rename(app, c.id)),
  );
  // Overviews have no plan symbol to find.
  if (isSectionView(c) || viewOf(c) === 'camera') {
    actions.append(
      button('Find', 'Select its symbol in the plan', () => {
        if (c.levelId && c.levelId !== app.levelId) app.setLevel(c.levelId);
        app.select({ type: 'camera', id: c.id });
        app.ui.showPanel('properties');
      }),
    );
  }
  actions.append(button('Delete', 'Delete this view', () => void remove(app, c.id), 'danger'));
  info.append(name, meta, actions);
  card.append(thumb, info);
  return card;
}

registerSidePanel({
  id: 'cameras',
  label: 'Cameras',
  order: 30,
  render(app, root) {
    const rt = runtime();
    root.append(el('h3', 'panel-title', 'Cameras'));
    const top = el('div', 'cam-row');
    top.append(
      button('Save Current View…', 'Save what the 3D view shows as a named camera view', () => app.runCommand('cameras.save'), 'primary'),
      button('Camera', 'Camera tool: drag in the plan from the eye toward what it looks at', () => app.setTool('camera')),
      button('Section', 'Section/Elevation tool: drag a cut line across the plan', () => app.setTool('section')),
    );
    root.append(top);
    const active = rt?.views.active;
    if (active && active.kind !== 'playback' && active.kind !== 'vr') {
      const now = el('div', 'cam-now');
      now.append(el('span', '', `Showing: ${active.title}`), button('Exit View', 'Return to the normal 3D view (Esc)', () => rt?.views.exit()));
      root.append(now);
    }

    const quick = section(root, 'Views');
    const row1 = el('div', 'cam-chips');
    row1.append(
      button('Perspective', 'Perspective overview of the whole model', () => app.runCommand('cameras.perspectiveOverview')),
      button('Orthographic', 'Orthographic overview', () => app.runCommand('cameras.orthoOverview')),
      button('Floor', 'Floor overview of the current floor (ceilings and floors above removed)', () => app.runCommand('cameras.floorOverview')),
      button('Isometric', 'Isometric overview', () => app.runCommand('cameras.isometric')),
    );
    const row2 = el('div', 'cam-chips');
    row2.append(
      el('span', 'cam-chips-label', 'Elevations'),
      button('Front', 'Front elevation (bottom of the plan)', () => app.runCommand('cameras.elevationFront')),
      button('Back', 'Back elevation (top of the plan)', () => app.runCommand('cameras.elevationBack')),
      button('Left', 'Left elevation', () => app.runCommand('cameras.elevationLeft')),
      button('Right', 'Right elevation', () => app.runCommand('cameras.elevationRight')),
    );
    quick.append(row1, row2);

    const cams = camerasOf(app.store.data);
    const saved = section(root, `Saved Views (${cams.length})`);
    if (!cams.length) saved.append(el('p', 'muted hint', 'No saved views yet. Use the Camera or Section tools, an elevation, or Save Current View.'));
    for (const c of cams) saved.append(cameraCard(app, c));

    const paths = pathsOf(app.store.data);
    const pb = section(root, `Walkthrough Paths (${paths.length})`);
    const pathRow = el('div', 'cam-row');
    pathRow.append(button('Draw Path', 'Walkthrough Path tool: click points along the route', () => app.setTool('walk-path')));
    pb.append(pathRow);
    if (!paths.length) pb.append(el('p', 'muted hint', 'Draw a path through the house, then play it or record it as a video.'));
    for (const p of paths) {
      const s = samplePath(p.points, { closed: !!p.closed });
      const row = el('div', 'cam-path' + (rt?.player.playingPathId === p.id ? ' active' : ''));
      const info = el('div', 'cam-info');
      const level = app.store.level(p.levelId)?.name ?? '';
      info.append(el('div', 'cam-name', p.name), el('div', 'cam-meta', `${level} · ${formatLength(s.length)} · ${formatDuration(pathDuration(p))}`));
      const actions = el('div', 'cam-actions');
      actions.append(
        rt?.player.playingPathId === p.id
          ? button('■ Stop', 'Stop playback', () => rt.player.stop(), 'primary')
          : button('▶ Play', 'Walk along this path in 3D', () => rt?.player.playPath(p.id), 'primary'),
        button('● Record', 'Play the path and record it as a video', () => {
          app.select({ type: 'walkpath', id: p.id });
          app.runCommand('cameras.playPath');
        }),
        button('Find', 'Select the path in the plan', () => {
          if (p.levelId !== app.levelId) app.setLevel(p.levelId);
          app.select({ type: 'walkpath', id: p.id });
          app.ui.showPanel('properties');
        }),
      );
      info.append(actions);
      row.append(info);
      pb.append(row);
    }

    const out = section(root, 'Record & Export');
    const recRow = el('div', 'cam-chips');
    recRow.append(
      rt?.recorder.active
        ? button('■ Stop Recording', 'Stop and save the video', () => app.runCommand('cameras.recordStop'), 'danger')
        : button('● Record…', 'Record the 3D view to a video while you orbit or walk', () => app.runCommand('cameras.recordStart')),
      button('Orbital Path', 'Create Orbital Walkthrough Path: a circle around the 3D view’s focal point', () => app.runCommand('cameras.turntable')),
    );
    const expRow = el('div', 'cam-chips');
    expRow.append(
      button('360° Panorama…', 'Export a 360° panorama from the current camera position', () => app.runCommand('cameras.panorama')),
      button('Enter VR', 'View the model in a VR headset (WebXR)', () => app.runCommand('cameras.vr')),
    );
    out.append(recRow, expRow);
  },
});
