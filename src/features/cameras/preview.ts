// Walkthrough Preview side window [M p.1273]: preview part or all of a
// walkthrough path before recording it. View › Walkthrough Preview, 3D ›
// Walkthroughs › Walkthrough Preview, or the Walkthrough Preview edit button
// on a selected path.
//
//   Active Walkthrough  the path shown (Define… opens its specification)
//   Preview             the current frame; plays in the window
//   Slider              the current frame, with the key frames as diamonds
//   Preview Controls    previous/next key frame, previous/next frame, play
//                       from the beginning or the current frame, Create
//                       Camera View, Record Walkthrough
//   Key Frames          the same editor as the path's specification
//
// Frames are rendered with the main renderer at the window's size (in a
// frame hook when the 3D view is showing, so the view never flickers).

import type { App } from '../../core/app';
import { registerSidePanel, type Field } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { camerasOf, findPath, newCameraId, pathsOf, type WalkPath } from './data';
import { keyFramesField } from './entities';
import { distanceAtTime, isKeyFrame, pathTracks, type PathTracks } from './keys';
import { nextNumberedName, samplePath } from './math';
import { makeRun, pathFov, pathPoseAt, poseAt, runTo, type PathRun } from './playback';
import { runtime } from './runtime';

export const PREVIEW_WINDOW = 'walkthrough-preview';

/** Steps per second for Go to Previous / Next Frame (the recording frame rate). */
const FRAME_STEP = 1 / 30;

interface PreviewState {
  pathId: string | null;
  /** Current Frame, as seconds into the walkthrough. */
  time: number;
  playing: boolean;
  /** Playback run (heading carried from frame to frame). */
  run: PathRun | null;
  lastTick: number;
  /** Seconds since the last frame drawn while playing (turns the heading as playback does). */
  lastDt: number;
  raf: number;
  /** A frame is waiting to be drawn. */
  pending: boolean;
}

const state: PreviewState = { pathId: null, time: 0, playing: false, run: null, lastTick: 0, lastDt: FRAME_STEP, raf: 0, pending: false };

/** The preview image; kept across window refreshes so the frame stays while the panel rebuilds. */
let canvas: HTMLCanvasElement | null = null;
/** Live parts of the window updated while playing (without rebuilding it). */
let liveUi: { slider: HTMLInputElement; time: HTMLElement; play: HTMLButtonElement } | null = null;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', text = ''): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}

/** The path the window shows: the chosen one, else the selected one, else the first on this floor. */
export function previewPath(app: App): WalkPath | undefined {
  const d = app.store.data;
  let p = state.pathId ? findPath(d, state.pathId) : undefined;
  if (!p) {
    const sel = app.selection.find((s) => s.type === 'walkpath');
    p = (sel && findPath(d, sel.id)) || pathsOf(d).find((x) => x.levelId === app.levelId) || pathsOf(d)[0];
    if (p) state.pathId = p.id;
  }
  return p;
}

function tracksOf(path: WalkPath): PathTracks {
  return pathTracks(path, samplePath(path.points, { closed: !!path.closed, step: 3 }));
}

/** Open the window (on a path, if given). */
export function showWalkPreview(app: App, pathId?: string): void {
  if (pathId && pathId !== state.pathId) {
    stopPreview();
    state.pathId = pathId;
    state.time = 0;
  }
  app.ui.sideWindows.show(PREVIEW_WINDOW);
  requestFrame(app);
}

export function walkPreviewOpen(app: App): boolean {
  const w = app.ui.sideWindows;
  return w.isVisible ? w.isVisible(PREVIEW_WINDOW) : w.isOpen(PREVIEW_WINDOW);
}

// ---------------------------------------------------------------------------
// Rendering

function threeShowing(app: App): boolean {
  const c = app.view3d.renderer.domElement;
  return c.clientWidth > 0 && c.clientHeight > 0;
}

/** Draw the current frame soon (in the 3D view's frame when it is showing). */
function requestFrame(app: App): void {
  state.pending = true;
  if (threeShowing(app)) return;
  requestAnimationFrame(() => drawPending(app));
}

/** Frame hook: draw a waiting frame before the 3D view renders its own. */
export function previewFrameHook(app: App, dt: number): void {
  if (state.playing) tick(app, dt);
  if (state.pending) drawPending(app);
}

function drawPending(app: App): void {
  if (!state.pending) return;
  state.pending = false;
  const c = canvas;
  if (!c || !c.isConnected) return;
  const path = previewPath(app);
  const views = runtime()?.views;
  const ctx = c.getContext('2d');
  if (!ctx) return;
  const w = Math.max(64, Math.round(c.clientWidth * Math.min(devicePixelRatio || 1, 2)));
  const h = Math.max(40, Math.round(w * 0.625));
  if (c.width !== w || c.height !== h) {
    c.width = w;
    c.height = h;
  }
  if (!path || !views) {
    ctx.clearRect(0, 0, w, h);
    return;
  }
  let pose: { position: { x: number; y: number; z: number }; look: { x: number; y: number; z: number }; fov: number } | null = null;
  if (state.playing && state.run) {
    const p = poseAt(state.run, distanceAtTime(state.run.tracks, state.time), state.lastDt);
    pose = { ...p, fov: pathFov(app, path) };
  } else pose = pathPoseAt(app, path, state.time);
  if (!pose) return;
  const cam: SavedCamera = {
    id: '__walkthrough-preview',
    name: path.name,
    kind: 'perspective',
    view: 'camera',
    position: { x: pose.position.x, y: pose.position.y, z: pose.position.z },
    target: { x: pose.look.x, y: pose.look.y, z: pose.look.z },
    fov: pose.fov,
    levelId: path.levelId,
  };
  const img = views.renderImage(cam, w, h);
  if (img) ctx.drawImage(img, 0, 0, w, h);
}

// ---------------------------------------------------------------------------
// Playing in the window

function tick(app: App, dt: number): void {
  const path = previewPath(app);
  const run = state.run;
  // Closing the window (or losing the path) stops the preview.
  if (!path || !run || !canvas?.isConnected) {
    stopPreview();
    return;
  }
  state.time += dt;
  state.lastDt = dt;
  if (state.time >= run.tracks.duration) {
    state.time = run.tracks.duration;
    state.playing = false;
  }
  state.pending = true;
  updateLive(app);
}

/** Without the 3D view showing, the window keeps its own clock. */
function ownLoop(app: App): void {
  cancelAnimationFrame(state.raf);
  if (!state.playing) return;
  state.raf = requestAnimationFrame((now) => {
    if (!state.playing) return;
    if (!threeShowing(app)) {
      const dt = state.lastTick ? Math.min(0.1, (now - state.lastTick) / 1000) : 0;
      state.lastTick = now;
      tick(app, dt);
      drawPending(app);
    } else state.lastTick = 0;
    ownLoop(app);
  });
}

function play(app: App, fromStart: boolean): void {
  const path = previewPath(app);
  if (!path) return;
  const run = makeRun(app, path);
  if (!run) return;
  if (fromStart || state.time >= run.tracks.duration - 1e-6) state.time = 0;
  // Heading as it would be at the current frame.
  runTo(run, state.time);
  state.lastDt = state.time > 0 ? FRAME_STEP : 1;
  state.run = run;
  state.playing = true;
  state.lastTick = 0;
  updateLive(app);
  ownLoop(app);
}

export function stopPreview(): void {
  state.playing = false;
  state.run = null;
  cancelAnimationFrame(state.raf);
}

function seek(app: App, t: number): void {
  const path = previewPath(app);
  if (!path) return;
  stopPreview();
  const d = tracksOf(path).duration;
  state.time = Math.max(0, Math.min(d, t));
  updateLive(app);
  requestFrame(app);
}

function updateLive(app: App): void {
  const ui = liveUi;
  const path = previewPath(app);
  if (!ui || !path || !ui.slider.isConnected) return;
  const d = state.run?.tracks.duration ?? tracksOf(path).duration;
  ui.slider.value = String(state.time);
  ui.time.textContent = `${state.time.toFixed(1)} s of ${d.toFixed(1)} s`;
  ui.play.replaceChildren(icon(state.playing ? 'pause' : 'play'));
  ui.play.title = state.playing ? 'Pause the preview' : 'Play Walkthrough Preview from Current Frame';
}

// ---------------------------------------------------------------------------
// Create Camera View

function createCameraView(app: App, path: WalkPath): void {
  const pose = pathPoseAt(app, path, state.time);
  if (!pose) return;
  const level = app.store.level(path.levelId);
  const used = camerasOf(app.store.data).map((c) => c.name);
  const cam: SavedCamera = {
    id: newCameraId(),
    name: nextNumberedName('Camera', used),
    kind: 'perspective',
    view: 'camera',
    position: { x: pose.position.x, y: pose.position.y, z: pose.position.z },
    target: { x: pose.look.x, y: pose.look.y, z: pose.look.z },
    fov: pose.fov,
    levelId: path.levelId,
    eyeHeight: Math.round((pose.position.y - (level?.elevation ?? 0)) * 100) / 100,
  };
  app.store.commit((d) => {
    d.cameras ??= [];
    d.cameras.push(cam);
  });
  runtime()?.views.open(cam.id);
}

// ---------------------------------------------------------------------------
// The window

type IconName = 'prevKey' | 'prev' | 'next' | 'nextKey' | 'play' | 'pause' | 'start' | 'camera' | 'record';

const ICON_PATHS: Record<IconName, string> = {
  prevKey: '<path d="M4 4v12" stroke-width="1.6"/><path d="M15 4l-6 6 6 6z" fill="currentColor"/><path d="M9 7l-3 3 3 3" fill="currentColor"/>',
  prev: '<path d="M6 4v12" stroke-width="1.6"/><path d="M15 4l-7 6 7 6z" fill="currentColor"/>',
  next: '<path d="M14 4v12" stroke-width="1.6"/><path d="M5 4l7 6-7 6z" fill="currentColor"/>',
  nextKey: '<path d="M16 4v12" stroke-width="1.6"/><path d="M5 4l6 6-6 6z" fill="currentColor"/><path d="M11 7l3 3-3 3" fill="currentColor"/>',
  play: '<path d="M6 4l10 6-10 6z" fill="currentColor"/>',
  pause: '<path d="M6 4h3v12H6zM11 4h3v12h-3z" fill="currentColor"/>',
  start: '<path d="M4 4v12" stroke-width="1.6"/><path d="M7 4l10 6-10 6z" fill="currentColor"/>',
  camera: '<rect x="2.5" y="6" width="10" height="8" rx="1" stroke-width="1.4"/><path d="M12.5 9l5-2.5v7l-5-2.5z" fill="currentColor"/>',
  record: '<circle cx="10" cy="10" r="5" fill="#d8392b" stroke="none"/>',
};

function icon(name: IconName): SVGSVGElement {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  s.setAttribute('viewBox', '0 0 20 20');
  s.setAttribute('width', '16');
  s.setAttribute('height', '16');
  s.setAttribute('fill', 'none');
  s.setAttribute('stroke', 'currentColor');
  s.setAttribute('aria-hidden', 'true');
  s.innerHTML = ICON_PATHS[name];
  return s;
}

function iconButton(name: IconName, title: string, run: () => void, disabled = false): HTMLButtonElement {
  const b = el('button', 'cam-wp-btn');
  b.type = 'button';
  b.title = title;
  b.setAttribute('aria-label', title);
  b.disabled = disabled;
  b.append(icon(name));
  b.addEventListener('click', () => {
    run();
    b.blur();
  });
  return b;
}

function textButton(label: string, title: string, run: () => void, iconName?: IconName): HTMLButtonElement {
  const b = el('button', 'cam-wp-text');
  b.type = 'button';
  b.title = title;
  if (iconName) b.append(icon(iconName));
  b.append(document.createTextNode(label));
  b.addEventListener('click', () => {
    run();
    b.blur();
  });
  return b;
}

function render(app: App, root: HTMLElement): void {
  const wrap = el('div', 'cam-wp');
  root.append(wrap);
  const paths = pathsOf(app.store.data);
  const path = previewPath(app);
  if (!path) {
    stopPreview();
    liveUi = null;
    wrap.append(
      el('p', 'cam-wp-empty', 'There are no walkthrough paths in this plan. Draw one with 3D › Walkthroughs › Create Walkthrough Path, then preview it here before recording it.'),
      textButton('Create Walkthrough Path', 'Walkthrough Path tool: click points along the route', () => app.setTool('walk-path')),
    );
    return;
  }
  const tracks = tracksOf(path);
  if (state.time > tracks.duration) state.time = tracks.duration;

  // Active Walkthrough
  const head = el('div', 'cam-wp-row');
  const sel = el('select', 'cam-wp-select');
  sel.setAttribute('aria-label', 'Active Walkthrough');
  for (const p of paths) {
    const o = el('option', '', `${p.name} (${app.store.level(p.levelId)?.name ?? ''})`);
    o.value = p.id;
    sel.append(o);
  }
  sel.value = path.id;
  sel.addEventListener('keydown', (e) => e.stopPropagation());
  sel.addEventListener('change', () => {
    stopPreview();
    state.pathId = sel.value;
    state.time = 0;
    sel.blur();
    app.ui.refreshPanels();
  });
  head.append(
    el('span', 'cam-wp-label', 'Active Walkthrough'),
    sel,
    textButton('Define…', 'Open the Walkthrough Path Specification', () => openSpecDialog(app, [{ type: 'walkpath', id: path.id }])),
  );
  wrap.append(head);

  // Preview
  if (!canvas) {
    canvas = el('canvas', 'cam-wp-canvas');
    canvas.setAttribute('role', 'img');
  }
  canvas.setAttribute('aria-label', `Preview of ${path.name} at ${state.time.toFixed(1)} seconds`);
  wrap.append(canvas);

  // Slider with key frame diamonds
  const track = el('div', 'cam-wp-track');
  const slider = el('input', 'cam-wp-slider');
  slider.type = 'range';
  slider.min = '0';
  slider.max = String(Math.max(0.01, tracks.duration));
  slider.step = '0.01';
  slider.value = String(state.time);
  slider.setAttribute('aria-label', 'Current Frame');
  slider.addEventListener('input', () => seek(app, Number(slider.value)));
  slider.addEventListener('keydown', (e) => e.stopPropagation());
  const marks = el('div', 'cam-wp-marks');
  path.points.forEach((p, i) => {
    if (!isKeyFrame(p.key) && i !== 0 && !(i === path.points.length - 1 && !path.closed)) return;
    const m = el('span', `cam-wp-mark${isKeyFrame(p.key) ? ' key' : ''}`);
    m.style.left = `${tracks.duration > 0 ? ((tracks.frameTimes[i] ?? 0) / tracks.duration) * 100 : 0}%`;
    m.title = `Frame ${i + 1}: ${(tracks.frameTimes[i] ?? 0).toFixed(1)} s`;
    marks.append(m);
  });
  track.append(slider, marks);
  wrap.append(track);
  const time = el('div', 'cam-wp-time');
  wrap.append(time);

  // Preview Controls
  const keyTimes = path.points.map((_, i) => tracks.frameTimes[i] ?? 0).filter((_t, i) => i === 0 || isKeyFrame(path.points[i].key) || (i === path.points.length - 1 && !path.closed));
  keyTimes.push(tracks.duration);
  const controls = el('div', 'cam-wp-row cam-wp-controls');
  const playBtn = iconButton('play', 'Play Walkthrough Preview from Current Frame', () => {
    if (state.playing) {
      stopPreview();
      updateLive(app);
    } else play(app, false);
  });
  controls.append(
    iconButton('prevKey', 'Jump to Previous Key Frame', () => seek(app, [...keyTimes].reverse().find((t) => t < state.time - 1e-3) ?? 0)),
    iconButton('prev', 'Go to Previous Frame', () => seek(app, state.time - FRAME_STEP)),
    iconButton('next', 'Go to Next Frame', () => seek(app, state.time + FRAME_STEP)),
    iconButton('nextKey', 'Jump to Next Key Frame', () => seek(app, keyTimes.find((t) => t > state.time + 1e-3) ?? tracks.duration)),
    el('span', 'cam-wp-sep'),
    iconButton('start', 'Play Walkthrough Preview from Beginning', () => play(app, true)),
    playBtn,
  );
  wrap.append(controls);
  const actions = el('div', 'cam-wp-row');
  actions.append(
    textButton('Create Camera View', 'A Full Camera at the current frame’s position and angle', () => createCameraView(app, path), 'camera'),
    textButton('Record…', 'Record Walkthrough Along Path: render this path to a video', () => app.runCommand('cameras.recordPath'), 'record'),
  );
  wrap.append(actions);
  liveUi = { slider, time, play: playBtn };
  updateLive(app);

  // Key Frames
  const kf = el('div', 'cam-wp-keys');
  kf.append(el('div', 'cam-wp-heading', 'Key Frames'));
  const fields: Field[] = [keyFramesField(app, path)];
  app.ui.renderFields(kf, fields);
  wrap.append(kf);

  requestFrame(app);
}

registerSidePanel({
  id: PREVIEW_WINDOW,
  label: 'Walkthrough Preview',
  title: 'Walkthrough Preview',
  order: 62,
  dock: 'right',
  render,
});
