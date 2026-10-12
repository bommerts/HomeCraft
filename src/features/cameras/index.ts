// Cameras: saved camera views (plan.cameras, read by the layout feature),
// the Camera tool (Chief Architect's Full Camera), perspective / orthographic
// full and floor overviews, isometric overviews, exterior elevations, cross
// sections (also back clipped) and interior wall elevations (orthographic
// views with clip planes, poché and an earth fill below grade), camera
// specification dialogs, walkthrough videos (live recording, walkthrough and
// orbital paths rendered frame by frame to MP4), 360° panoramas and WebXR VR.
//
//   3D › Create Perspective / Orthographic View, Create Auto Elevations
//   3D › Camera View Options   Reset Saved Camera, Camera Info Bar
//   3D › Walkthroughs          paths, recording (pause, save frame), playback
//   3D › 3D View Defaults…     and Default Settings › Camera Tools
//   Tools › Active View         Edit Active View…, Save Active View
//   Edit Toolbar: Open Camera View (cameras), Record Walkthrough Along Path,
//   Create Orbital Walkthrough Path.
//   Toolbar group "Cameras", side panel "Cameras", layers cameras /
//   section-markers / walk-paths.

import './cameras.css';
import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { registerCommand, registerDefaultsSection, registerFeature, registerOverlay, registerPick3D, type Field } from '../../core/registry';
import { openDefaultsSection } from '../../core/ui/defaults-dialog';
import * as ic from '../../core/ui/icons/parts';
import { findCamera, findPath, pathsOf, viewOf, type ElevationSide } from './data';
import { pickedKeyFrame, pickKeyFrame } from './entities';
import { addKeyFrameAt, isKeyFrame, nearestOnPath, pathDuration } from './keys';
import { formatDuration, samplePath } from './math';
import { NOTE_TOOLS, SectionNotes, setNotesController } from './notes';
import { invalidateThumb } from './panel';
import { maxPanoramaWidth, panoramaOrigin, PANORAMA_SIZES, renderPanorama } from './panorama';
import { createOrbitalPath, Player } from './playback';
import { previewFrameHook, previewPath, PREVIEW_WINDOW, showWalkPreview, walkPreviewOpen } from './preview';
import { availableFormats, canEncodeOffline, DEFAULT_RECORD, docTitle, FRAME_RATES, QUALITIES, Recorder, VIDEO_SIZES, type RecordOptions } from './record';
import { runtime, setRuntime } from './runtime';
import { openActiveViewSpec } from './spec';
import {
  backClippedDefaultFields,
  cameraDefaultFields,
  floorOverviewDefaultFields,
  orthoOverviewDefaultFields,
  pathDefaultFields,
  sectionDefaultFields,
  viewDefaultFields,
  wallElevationDefaultFields,
} from './tools';
import { CameraViews, CLIPPED_PICK, sideName, type ActiveView } from './views';
import { VRSessionManager } from './vr';

// ---------------------------------------------------------------------------
// Per-user preferences for the dialogs (video options, panorama size...).

interface CameraPrefs {
  video: RecordOptions;
  panoSize: string;
  recordPath: boolean;
  /** Camera Info Bar in 3D views (off: Chief has no chrome inside its views). */
  infoBar: boolean;
}

function prefs(app: App): CameraPrefs {
  const raw = (app.prefs.get('cameras') ?? {}) as Partial<CameraPrefs> & { videoSize?: RecordOptions['size'] };
  const video = { ...DEFAULT_RECORD, ...(raw.video ?? {}) };
  if (!raw.video && raw.videoSize) video.size = raw.videoSize;
  return { video, panoSize: raw.panoSize ?? '4096', recordPath: raw.recordPath ?? false, infoBar: raw.infoBar === true };
}

function setPrefs(app: App, p: Partial<CameraPrefs>): void {
  app.prefs.set('cameras', { ...prefs(app), ...p });
}

const rt = () => runtime();

/** A camera or overview view (not playback or VR) is showing. */
function cameraViewShowing(): ActiveView | null {
  const a = rt()?.views.active;
  return a && a.kind !== 'playback' && a.kind !== 'vr' ? a : null;
}

// ---------------------------------------------------------------------------
// 3D › Create Perspective / Orthographic View

async function saveView(app: App): Promise<void> {
  const r = rt();
  if (!r) return;
  if (r.vr.active) return;
  const name = (await app.ui.prompt('Save Active View As — name', r.views.defaultName()))?.trim();
  if (!name) return;
  const id = r.views.saveCurrent(name);
  invalidateThumb(id);
  app.ui.toast(`Saved the view "${name}".`, 'success');
}

registerCommand({ id: 'cameras.save', label: 'Save Active View As…', menu: '3D/Cameras', order: 10, run: (app) => saveView(app) });
registerCommand({
  id: 'cameras.perspectiveOverview',
  label: 'Perspective Full Overview',
  menu: '3D/Cameras',
  order: 20,
  separator: true,
  run: () => rt()?.views.perspectiveOverview(),
});
registerCommand({
  id: 'cameras.orthoOverview',
  label: 'Orthographic Full Overview',
  menu: '3D/Cameras',
  order: 21,
  run: () => rt()?.views.orthoOverview(),
});
registerCommand({
  id: 'cameras.floorOverview',
  label: 'Perspective Floor Overview',
  menu: '3D/Cameras',
  order: 22,
  run: () => rt()?.views.floorOverview(undefined, false),
});
registerCommand({
  id: 'cameras.orthoFloorOverview',
  label: 'Orthographic Floor Overview',
  menu: '3D/Cameras',
  order: 22.5,
  run: () => rt()?.views.floorOverview(undefined, true),
});
registerCommand({
  id: 'cameras.isometric',
  label: 'Isometric Overview',
  menu: '3D/Cameras',
  order: 23,
  run: () => {
    const v = rt()?.views;
    if (!v) return;
    // Again while isometric: go round the next corner.
    v.isometric(v.active?.kind === 'isometric' ? (v.active.iso ?? 0) + 1 : 0);
  },
});
registerCommand({
  id: 'cameras.panel',
  label: 'Cameras Panel',
  menu: '3D/Cameras',
  order: 40,
  separator: true,
  run: (app) => app.ui.showPanel('cameras'),
});

// 3D › Create Auto Elevations

const sides: ElevationSide[] = ['front', 'back', 'left', 'right'];
sides.forEach((side, i) => {
  const cap = sideName(side);
  registerCommand({
    id: `cameras.elevation${cap}`,
    label: `${cap} Elevation`,
    menu: '3D/Views',
    order: 101 + i,
    run: () => void rt()?.views.elevation(side),
  });
});
registerCommand({
  id: 'cameras.elevationAll',
  label: 'All Elevations',
  menu: '3D/Views',
  order: 105,
  run: (app) => {
    const v = rt()?.views;
    if (!v) return;
    for (const s of ['back', 'left', 'right'] as const) if (!v.elevation(s)) return;
    if (v.elevation('front')) app.ui.toast('Front, back, left and right elevations saved.', 'success');
  },
});
registerCommand({
  id: 'cameras.exitView',
  label: 'Exit View',
  menu: '3D/Views',
  order: 130,
  separator: true,
  enabled: () => !!rt()?.views.active && rt()?.views.active?.kind !== 'vr',
  run: () => {
    const r = rt();
    if (r?.player.active) r.player.stop();
    else r?.views.exit();
  },
});

// ---------------------------------------------------------------------------
// Tools › Active View, 3D › Camera View Options

registerCommand({
  id: 'view.editActive',
  label: 'Edit Active View…',
  menu: 'Tools/Active View',
  order: 1,
  description: 'Open the specification dialog of the camera, overview or section shown in the active view.',
  enabled: () => !!cameraViewShowing(),
  run: (app) => openActiveViewSpec(app),
});
registerCommand({
  id: 'view.saveActive',
  label: 'Save Active View',
  menu: 'Tools/Active View',
  order: 2,
  description: 'Save the active camera view with the plan (its current position, for a saved view).',
  enabled: () => !!cameraViewShowing(),
  run: (app) => {
    const r = rt();
    const a = cameraViewShowing();
    if (!r || !a) return;
    if (!a.camId) {
      void saveView(app);
      return;
    }
    const c = findCamera(app.store.data, a.camId);
    if (!c) return;
    r.views.updateFromView(a.camId);
    invalidateThumb(a.camId);
    app.ui.toast(`Saved "${c.name}".`, 'success');
  },
});
const savedShowing = (): boolean => !!cameraViewShowing()?.camId;
registerCommand({
  id: 'cameras.resetSavedAll',
  label: 'Reset Saved Camera (All)',
  menu: '3D/Camera View Options',
  order: 900,
  description: 'Undo every change made to the active saved view since it was opened.',
  enabled: savedShowing,
  run: () => void rt()?.views.resetSaved(),
});
registerCommand({
  id: 'cameras.resetSavedPosition',
  label: 'Reset Saved Camera (Position)',
  menu: '3D/Camera View Options',
  order: 901,
  description: 'Put the active saved view’s camera back where it is saved.',
  enabled: savedShowing,
  run: () => void rt()?.views.resetSaved(),
});
registerCommand({
  id: 'cameras.showBar',
  label: 'Camera Info Bar in 3D Views',
  menu: '3D/Camera View Options',
  order: 902,
  description: 'Show the view’s name and quick buttons at the top of camera views.',
  checked: (app) => prefs(app).infoBar,
  run: (app) => {
    const on = !prefs(app).infoBar;
    setPrefs(app, { infoBar: on });
    const v = rt()?.views;
    if (v) {
      v.showBar = on;
      v.updateBar();
    }
  },
});

// ---------------------------------------------------------------------------
// 3D › Walkthroughs

function recordFields(form: RecordOptions): Field[] {
  return [
    { kind: 'select', label: 'Video Format', value: form.format, options: availableFormats(), set: (v) => (form.format = v as RecordOptions['format']) },
    { kind: 'select', label: 'Resolution', value: form.size, options: VIDEO_SIZES, set: (v) => (form.size = v as RecordOptions['size']) },
    { kind: 'select', label: 'Frame Rate', value: String(form.fps), options: FRAME_RATES.map((f) => ({ value: String(f), label: `${f} frames per second` })), set: (v) => (form.fps = Number(v) || 30) },
    { kind: 'select', label: 'Quality', value: form.quality, options: QUALITIES, set: (v) => (form.quality = v as RecordOptions['quality']) },
  ];
}

/** Record Walkthrough Options [M p.1277]. Returns the options, or null if cancelled. */
async function recordOptionsDialog(app: App, title: string, note: string): Promise<RecordOptions | null> {
  const form: RecordOptions = { ...prefs(app).video };
  if (!availableFormats().some((f) => f.value === form.format)) form.format = availableFormats()[0].value;
  const res = await app.ui.dialog({
    title,
    width: '460px',
    body: (el) => {
      const t = document.createElement('p');
      t.className = 'muted';
      t.textContent = note;
      el.append(t);
    },
    sections: [{ title: 'Video', fields: recordFields(form) }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Record', primary: true },
    ],
  });
  if (res !== 'ok') return null;
  setPrefs(app, { video: { ...form, fileName: undefined } });
  return form;
}

registerCommand({
  id: 'cameras.recordStart',
  label: 'Record Walkthrough',
  menu: '3D/Record',
  order: 201,
  enabled: () => !rt()?.recorder.active,
  run: async (app) => {
    const r = rt();
    if (!r) return;
    const opts = await recordOptionsDialog(app, 'Record Walkthrough Options', 'The 3D view is recorded as you move the camera. Pause Recording lets you move it without recording; Save Frame then adds single views. Stop Recording saves the video.');
    if (!opts) return;
    if (r.recorder.start(opts)) app.ui.toast('Recording the 3D view — orbit, walk or play a path. Stop Recording saves the video.');
  },
});
registerCommand({
  id: 'cameras.recordPause',
  label: 'Pause Recording',
  menu: '3D/Record',
  order: 201.5,
  enabled: () => !!rt()?.recorder.active,
  checked: () => !!rt()?.recorder.paused,
  run: () => rt()?.recorder.togglePause(),
});
registerCommand({
  id: 'cameras.recordStop',
  label: 'Stop Recording',
  menu: '3D/Record',
  order: 202,
  enabled: () => !!rt()?.recorder.active,
  run: () => {
    const r = rt();
    if (!r) return;
    if (r.player.active) r.player.stop();
    else void r.recorder.stop(true);
  },
});
registerCommand({
  id: 'cameras.saveFrame',
  label: 'Save Frame',
  menu: '3D/Record',
  order: 202.5,
  description: 'While recording is paused, add the current view to the video as one frame.',
  enabled: () => !!rt()?.recorder.paused,
  run: () => rt()?.recorder.saveFrame(),
});

async function playPathDialog(app: App, opts: { record?: boolean; pathId?: string } = {}): Promise<void> {
  const r = rt();
  if (!r) return;
  const paths = pathsOf(app.store.data);
  if (!paths.length) {
    const go = await app.ui.dialog({
      title: 'Play Walkthrough',
      body: 'There are no walkthrough paths yet. Draw one with 3D › Walkthroughs › Create Walkthrough Path: click points along the route through the house, then double-click to finish.',
      buttons: [
        { id: 'cancel', label: 'Close' },
        { id: 'draw', label: 'Draw a Path', primary: true },
      ],
    });
    if (go === 'draw') app.setTool('walk-path');
    return;
  }
  const sel = opts.pathId ?? app.selection.find((s) => s.type === 'walkpath')?.id;
  const p = prefs(app);
  const video: RecordOptions = { ...p.video };
  if (!availableFormats().some((f) => f.value === video.format)) video.format = availableFormats()[0].value;
  const form = {
    pathId: sel && paths.some((x) => x.id === sel) ? sel : (paths.find((x) => x.levelId === app.levelId) ?? paths[0]).id,
    record: opts.record ?? p.recordPath,
  };
  const label = (id: string): string => {
    const x = paths.find((q) => q.id === id)!;
    return `${x.name} — ${app.store.level(x.levelId)?.name ?? ''}, ${formatDuration(pathDuration(x))}`;
  };
  const res = await app.ui.dialog({
    title: opts.record ? 'Record Walkthrough Along Path' : 'Play Walkthrough',
    width: '480px',
    body: (el) => {
      const t = document.createElement('p');
      t.className = 'muted';
      t.textContent = canEncodeOffline()
        ? 'A recorded walkthrough is rendered frame by frame, so the video is smooth however long each frame takes. Esc or Stop cancels.'
        : 'The walkthrough is recorded as it plays.';
      el.append(t);
    },
    sections: [
      {
        title: 'Walkthrough',
        fields: [
          { kind: 'select', label: 'Path', value: form.pathId, options: paths.map((x) => ({ value: x.id, label: label(x.id) })), set: (v) => (form.pathId = v) },
          { kind: 'checkbox', label: 'Record a video', value: form.record, set: (v) => (form.record = v) },
        ],
      },
      { title: 'Record Walkthrough Options', fields: recordFields(video) },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'play', label: form.record ? 'Record' : 'Play', primary: true },
    ],
  });
  if (res !== 'play') return;
  setPrefs(app, { recordPath: opts.record ? p.recordPath : form.record, video });
  const path = findPath(app.store.data, form.pathId);
  r.player.playPath(form.pathId, { record: form.record ? { ...video, fileName: `${docTitle()} ${path?.name ?? 'walkthrough'}` } : null });
}

registerCommand({ id: 'cameras.playPath', label: 'Play Walkthrough…', menu: '3D/Record', order: 241, run: (app) => playPathDialog(app) });

/** The camera an orbital path is made around: the selected camera symbol, else the active camera view or overview. */
function orbitSource(app: App): { position: { x: number; y: number; z: number }; target: { x: number; y: number; z: number }; levelId?: string } | null {
  const selected = app.selection.length === 1 && app.selection[0].type === 'camera' ? findCamera(app.store.data, app.selection[0].id) : undefined;
  if (selected && selected.kind === 'perspective') return selected;
  const v = app.view3d;
  if (v.orthoCamera || v.mode === 'walk') return null;
  const a = rt()?.views.active;
  if (a && (a.kind === 'playback' || a.kind === 'vr')) return null;
  const p = v.perspCamera.position;
  const t = v.orbit.target;
  return { position: { x: p.x, y: p.y, z: p.z }, target: { x: t.x, y: t.y, z: t.z }, levelId: a?.levelId };
}

registerCommand({
  id: 'cameras.turntable',
  label: 'Create Orbital Walkthrough Path',
  menu: '3D/Record',
  order: 242,
  description: 'A circular walkthrough path around the camera’s focal point, every frame facing it.',
  enabled: (app) => !!orbitSource(app) && (app.selection.some((s) => s.type === 'camera') || !!app.views?.active && app.views.active.kind !== 'plan'),
  run: (app) => {
    const src = orbitSource(app);
    if (!src) return;
    const id = createOrbitalPath(app, src);
    if (!id) return;
    const path = findPath(app.store.data, id);
    if (path && path.levelId !== app.levelId) app.setLevel(path.levelId);
    app.select({ type: 'walkpath', id });
    app.ui.toast(`${path?.name ?? 'Orbital path'} created. Record it with Record Walkthrough Along Path on the Edit Toolbar.`, 'success');
  },
});
registerCommand({
  id: 'cameras.stopPlayback',
  label: 'Stop Playback',
  menu: '3D/Record',
  order: 243,
  enabled: () => !!rt()?.player.active,
  run: () => rt()?.player.stop(),
});

// ---------------------------------------------------------------------------
// 3D › Export 360° Panorama…, Virtual Reality

async function panoramaDialog(app: App): Promise<void> {
  const r = rt();
  if (!r) return;
  if (r.vr.active) return;
  const origin = panoramaOrigin(app);
  if (!origin) {
    await app.ui.dialog({
      title: 'Export 360° Panorama',
      body: 'Panoramas are taken from a perspective camera. Open a camera view or walk through the house to where you want to stand, then export again.',
    });
    return;
  }
  const max = maxPanoramaWidth(app.view3d.renderer);
  const options = PANORAMA_SIZES.filter((o) => Number(o.value) <= max);
  const p = prefs(app);
  const form = { size: options.some((o) => o.value === p.panoSize) ? p.panoSize : options[options.length - 1]?.value ?? '2048' };
  const res = await app.ui.dialog({
    title: 'Export 360° Panorama',
    width: '440px',
    body: (el) => {
      const t = document.createElement('p');
      t.className = 'muted';
      t.textContent = 'A spherical (equirectangular, 2:1) PNG from the current camera position, for 360° viewers and VR. For best results stand near the middle of the room.';
      el.append(t);
    },
    sections: [{ title: 'Image', fields: [{ kind: 'select', label: 'Size', value: form.size, options, set: (v) => (form.size = v) }] }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'export', label: 'Export', primary: true },
    ],
  });
  if (res !== 'export') return;
  setPrefs(app, { panoSize: form.size });
  app.ui.toast('Rendering the panorama…');
  await new Promise((res2) => setTimeout(res2, 30));
  const blob = await renderPanorama(app, origin.position, origin.yaw, Number(form.size));
  const saved = await app.files.save(`${docTitle()} 360.png`.replace(/[\\/:*?"<>|]/g, '-'), blob, [{ name: 'PNG image', extensions: ['png'] }]);
  if (saved) app.ui.toast('Panorama exported.', 'success');
}

registerCommand({ id: 'cameras.panorama', label: 'Export 360° Panorama…', menu: '3D', order: 280, separator: true, run: (app) => panoramaDialog(app) });
registerCommand({
  id: 'cameras.vr',
  label: 'Enter VR',
  menu: '3D',
  order: 281,
  checked: () => !!rt()?.vr.active,
  run: () => {
    const r = rt();
    if (!r) return;
    if (r.vr.active) r.vr.exit();
    else void r.vr.enter();
  },
});

// ---------------------------------------------------------------------------
// Default Settings › Camera Tools [M p.1147–1150]

const TOOLS = ['Camera Tools'];
registerDefaultsSection({ id: 'cameras', title: '3D View Defaults', order: 70, path: [...TOOLS, '3D View Defaults'], keywords: ['camera', '3d view', 'bump', 'walls'], fields: viewDefaultFields });
registerDefaultsSection({ id: 'cameras.fullCamera', title: 'Full Camera Defaults', order: 71, path: [...TOOLS, 'Full Camera'], keywords: ['camera', 'eye height', 'field of view'], fields: cameraDefaultFields });
registerDefaultsSection({
  id: 'cameras.perspectiveFloorOverview',
  title: 'Perspective Floor Overview Defaults',
  order: 72,
  path: [...TOOLS, 'Perspective Floor Overview'],
  keywords: ['overview', 'floor overview'],
  fields: (app) => floorOverviewDefaultFields(app, false),
});
registerDefaultsSection({
  id: 'cameras.orthoFullOverview',
  title: 'Orthographic Full Overview Defaults',
  order: 73,
  path: [...TOOLS, 'Orthographic Full Overview'],
  keywords: ['overview', 'orthographic', 'isometric'],
  fields: orthoOverviewDefaultFields,
});
registerDefaultsSection({
  id: 'cameras.orthoFloorOverview',
  title: 'Orthographic Floor Overview Defaults',
  order: 74,
  path: [...TOOLS, 'Orthographic Floor Overview'],
  keywords: ['overview', 'floor overview', 'orthographic'],
  fields: (app) => floorOverviewDefaultFields(app, true),
});
registerDefaultsSection({
  id: 'cameras.section',
  title: 'Cross Section/Elevation Defaults',
  order: 75,
  path: [...TOOLS, 'Cross Section/Elevation'],
  keywords: ['section', 'elevation', 'poche'],
  fields: sectionDefaultFields,
});
registerDefaultsSection({
  id: 'cameras.backClipped',
  title: 'Back Clipped Cross Section Defaults',
  order: 76,
  path: [...TOOLS, 'Back Clipped Cross Section'],
  keywords: ['section', 'back clip'],
  fields: backClippedDefaultFields,
});
registerDefaultsSection({
  id: 'cameras.wallElevation',
  title: 'Wall Elevation Defaults',
  order: 77,
  path: [...TOOLS, 'Wall Elevation'],
  keywords: ['wall elevation', 'interior elevation'],
  fields: wallElevationDefaultFields,
});
registerDefaultsSection({
  id: 'cameras.walkPath',
  title: 'Walkthrough Path Defaults',
  order: 78,
  path: [...TOOLS, 'Walkthrough Path'],
  keywords: ['walkthrough', 'path', 'video'],
  fields: pathDefaultFields,
});

registerCommand({
  id: 'cameras.viewDefaults',
  label: '3D View Defaults…',
  menu: '3D',
  order: 290,
  run: (app) => openDefaultsSection('cameras', app),
});

// ---------------------------------------------------------------------------
// Edit Toolbar

const one = (refs: EntityRef[], type: string): string | null => (refs.length === 1 && refs[0].type === type ? refs[0].id : null);

registerEditTool({
  id: 'camera.openView',
  label: 'Open Camera View',
  order: 260,
  types: ['camera'],
  multi: false,
  description: 'Open (or bring forward) the 3D view of this camera.',
  run: (app, refs) => {
    const id = one(refs, 'camera');
    if (!id) return;
    const c = findCamera(app.store.data, id);
    if (!c) return;
    // A saved view's own tab comes back; otherwise it opens in a new one.
    const v = viewOf(c);
    app.views.open(v === 'camera' ? 'camera' : v === 'section' || v === 'elevation' || v === 'wall-elevation' ? 'elevation' : 'overview', { camId: id });
  },
});
registerEditTool({
  id: 'cameras.orbitalFromCamera',
  icon: 'cameras.turntable',
  label: 'Create Orbital Walkthrough Path',
  order: 262,
  types: ['camera'],
  multi: false,
  views: ['plan'],
  description: 'A circular walkthrough path around this camera’s focal point.',
  appliesTo: (app, refs) => findCamera(app.store.data, refs[0]?.id ?? '')?.kind === 'perspective',
  run: (app) => app.runCommand('cameras.turntable'),
});
registerEditTool({
  id: 'cameras.recordAlongPath',
  icon: 'cameras.recordStart',
  label: 'Record Walkthrough Along Path',
  order: 271,
  types: ['walkpath'],
  multi: false,
  description: 'Render this walkthrough path to a video.',
  run: (app, refs) => void playPathDialog(app, { record: true, pathId: one(refs, 'walkpath') ?? undefined }),
});
registerCommand({
  id: 'cameras.recordPath',
  label: 'Record Walkthrough Along Path…',
  menu: '3D/Record',
  order: 241.5,
  description: 'Render a walkthrough path to a video: the selected path, or the one in the Walkthrough Preview.',
  enabled: (app) => pathsOf(app.store.data).length > 0,
  run: (app) => {
    const sel = app.selection.find((s) => s.type === 'walkpath')?.id;
    const shown = walkPreviewOpen(app) ? previewPath(app)?.id : undefined;
    void playPathDialog(app, { record: true, pathId: shown ?? sel });
  },
});

registerEditTool({
  id: 'cameras.deleteKeyFrame',
  icon: ic.svg(
    ic.p('M2 16c3-1 4-6 8-7s5 2 8-1', 'none', ic.C.purple, 1.4) +
      ic.r(6.5, 6.5, 5.5, 4.5, ic.C.paper, ic.C.line, 0.9) +
      ic.p('M12 7.6l2.4-1.3v4.3L12 9.4z', ic.C.line, ic.C.line, 0.7) +
      ic.l(12.5, 12.5, 18, 18, ic.C.red, 1.6) +
      ic.l(18, 12.5, 12.5, 18, ic.C.red, 1.6),
  ),
  label: 'Delete Key Frame',
  order: 272.5,
  types: ['walkpath'],
  multi: false,
  views: ['plan'],
  description: 'Remove the selected key frame (the one nearest where the path was clicked): the camera goes back to following the path there.',
  enabled: (app, refs) => {
    const path = findPath(app.store.data, refs[0]?.id ?? '');
    const i = path ? pickedKeyFrame(path.id) : undefined;
    return !!path && i !== undefined && isKeyFrame(path.points[i]?.key);
  },
  run: (app, refs) => {
    const id = one(refs, 'walkpath');
    const i = id ? pickedKeyFrame(id) : undefined;
    if (!id || i === undefined) return;
    app.store.commit((d) => {
      const p = findPath(d, id);
      if (p?.points[i]) delete p.points[i].key;
    });
    app.ui.setHint(`Key frame ${i + 1} removed.`);
  },
});

/** A preview pane with a play triangle. */
const PREVIEW_ICON = ic.svg(
  ic.r(2, 4, 16, 11, ic.C.glass, ic.C.line, 0.9, 1) + ic.p('M8 7.2l5 2.3-5 2.3z', ic.C.line, ic.C.line, 0.7) + ic.l(4, 17.5, 16, 17.5, ic.C.purple, 1.2) + ic.c(9, 17.5, 1.3, ic.C.blue, ic.C.paper, 0.6),
);

registerEditTool({
  id: 'cameras.walkPreview',
  icon: PREVIEW_ICON,
  label: 'Walkthrough Preview',
  order: 273,
  types: ['walkpath'],
  multi: false,
  description: 'Open the Walkthrough Preview side window on this path.',
  checked: (app, refs) => walkPreviewOpen(app) && previewPath(app)?.id === refs[0]?.id,
  run: (app, refs) => {
    const id = one(refs, 'walkpath');
    if (!id) return;
    if (walkPreviewOpen(app) && previewPath(app)?.id === id) app.ui.sideWindows.hide(PREVIEW_WINDOW);
    else showWalkPreview(app, id);
  },
});

// Add Key Frame [M p.1268]: the next click on the selected path adds a key frame there, with the
// camera's height, angles and speed at that place; Open Object then edits it (GENERAL › Key Frames).
let addingKeyTo: string | null = null;

/** Arm or end Add Key Frame (the Edit Toolbar shows the button pressed while armed). */
function setAddingKey(id: string | null): void {
  addingKeyTo = id;
  document.querySelectorAll<HTMLElement>('[data-id="cameras.addKeyFrame"]').forEach((b) => b.classList.toggle('active', !!id));
}

function keyTolerance(app: App): number {
  return 12 / Math.max(app.editor.zoom, 0.01);
}

function addingKeyPath(app: App): ReturnType<typeof findPath> {
  const id = addingKeyTo;
  if (!id) return undefined;
  if (app.tool !== 'select' || !app.selection.some((s) => s.type === 'walkpath' && s.id === id)) {
    setAddingKey(null);
    return undefined;
  }
  const path = findPath(app.store.data, id);
  if (!path) setAddingKey(null);
  return path;
}

/** A walkthrough path with a key frame camera on it and a plus. */
const ADD_KEY_ICON = ic.svg(
  ic.p('M2 16c3-1 4-6 8-7s5 2 8-1', 'none', ic.C.purple, 1.4) +
    ic.r(6.5, 6.5, 5.5, 4.5, ic.C.paper, ic.C.line, 0.9) +
    ic.p('M12 7.6l2.4-1.3v4.3L12 9.4z', ic.C.line, ic.C.line, 0.7) +
    ic.c(15.5, 15.5, 3.3, ic.C.green, ic.C.paper, 0.8) +
    ic.l(15.5, 13.6, 15.5, 17.4, ic.C.paper, 1.2) +
    ic.l(13.6, 15.5, 17.4, 15.5, ic.C.paper, 1.2),
);

registerEditTool({
  id: 'cameras.addKeyFrame',
  icon: ADD_KEY_ICON,
  label: 'Add Key Frame',
  order: 272,
  types: ['walkpath'],
  multi: false,
  views: ['plan'],
  description: 'Click on the selected walkthrough path to add a key frame there.',
  checked: (_app, refs) => !!addingKeyTo && addingKeyTo === refs[0]?.id,
  run: (app, refs) => {
    const id = one(refs, 'walkpath');
    if (!id) return;
    setAddingKey(addingKeyTo === id ? null : id);
    app.ui.setHint(addingKeyTo ? 'Add Key Frame: click on the selected path where the camera should change. Esc cancels.' : '');
    app.editor.requestDraw();
  },
});

registerOverlay({
  id: 'cameras.addKeyFrame',
  order: 5,
  draw(app, d) {
    const path = addingKeyPath(app);
    if (!path) return;
    const near = nearestOnPath(samplePath(path.points, { closed: !!path.closed, step: 3 }), app.editor.mouse);
    if (near.distance > keyTolerance(app)) return;
    const px = 1 / Math.max(app.editor.zoom, 0.01);
    d.circle(near.at, 5 * px, { stroke: { color: '#e0552f', width: 1.5 }, fill: 'rgba(224,85,47,0.25)' });
  },
  click(app, e) {
    const path = addingKeyPath(app);
    if (!path) return false;
    const id = path.id;
    setAddingKey(null);
    app.ui.setHint('');
    const near = nearestOnPath(samplePath(path.points, { closed: !!path.closed, step: 3 }), e.p);
    // A click away from the path ends the mode and selects as usual.
    if (near.distance > keyTolerance(app)) return false;
    let index = -1;
    app.store.commit((d) => {
      const p = findPath(d, id);
      if (!p) return;
      const r = addKeyFrameAt(p, e.p);
      p.points = r.points;
      index = r.index;
    });
    if (index >= 0) {
      pickKeyFrame(id, index);
      app.ui.setHint(`Key frame ${index + 1} added. Open Object (Ctrl+E) sets its camera angle, tilt, height, speed and pause.`);
    }
    app.ui.refreshPanels();
    return true;
  },
});

// ---------------------------------------------------------------------------
// 3D picking through clipped geometry

registerPick3D({
  id: CLIPPED_PICK,
  pick: (_app, hit, e) => rt()?.views.pickClipped(hit, e) ?? false,
});

// ---------------------------------------------------------------------------
// Camera Info Bar (opt-in) controls for the active view

function barButton(label: string, title: string, run: () => void, cls = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = label;
  b.title = title;
  if (cls) b.className = cls;
  b.addEventListener('click', () => {
    run();
    b.blur();
  });
  return b;
}

function barExtras(app: App, bar: HTMLElement, view: ActiveView): void {
  const r = rt();
  if (!r) return;
  if (view.kind === 'floor-overview') {
    const label = document.createElement('label');
    label.className = 'cam-bar-check';
    const cb = document.createElement('input');
    cb.type = 'checkbox';
    cb.checked = view.showLowerFloors !== false;
    cb.addEventListener('change', () => {
      r.views.setShowLowerFloors(cb.checked);
      cb.blur();
    });
    label.append(cb, document.createTextNode('Lower floors'));
    bar.append(label);
  }
  if (view.kind === 'isometric') {
    const q = view.iso ?? 0;
    bar.append(
      barButton('⟲', 'Rotate to the previous corner', () => r.views.isometric(q + 3)),
      barButton('⟳', 'Rotate to the next corner', () => r.views.isometric(q + 1)),
    );
  }
  bar.append(barButton('Edit View…', 'Edit Active View: this view’s specification', () => openActiveViewSpec(app)));
  if (view.camId) bar.append(barButton('Save View', 'Save Active View: keep the camera where it is now', () => app.runCommand('view.saveActive')));
  else bar.append(barButton('Save View…', 'Save Active View As: save this view with the plan', () => app.runCommand('cameras.save')));
}

// ---------------------------------------------------------------------------

registerFeature({
  id: 'cameras',
  init(app) {
    const views = new CameraViews(app);
    const recorder = new Recorder(app);
    const player = new Player(app, views, recorder);
    const vr = new VRSessionManager(app, views);
    setRuntime({ views, recorder, player, vr });
    // Annotating section and elevation views: Manual Dimension, Text and Draw Line work in them.
    const notes = new SectionNotes(app, views);
    views.notes = notes;
    setNotesController(notes);
    const coreSetTool = app.setTool.bind(app);
    app.setTool = (id: string) => {
      const kind = NOTE_TOOLS[id];
      if (kind && notes.sectionInFront()) {
        notes.arm(kind);
        return;
      }
      notes.disarm();
      coreSetTool(id);
    };
    // Walkthrough Preview frames are drawn just before the 3D view's own frame (no flicker).
    app.view3d.frameHooks.push((dt) => previewFrameHook(app, dt));
    // Chief: the key frame nearest the click that selects a walkthrough path is its selected key frame.
    app.editor.onSelectionChange(() => {
      const sel = app.selection;
      if (sel.length !== 1 || sel[0].type !== 'walkpath') return;
      const path = findPath(app.store.data, sel[0].id);
      if (!path) return;
      const m = app.editor.mouse;
      let best = 0;
      let bestDist = Infinity;
      path.points.forEach((q, i) => {
        const dd = Math.hypot(q.x - m.x, q.y - m.y);
        if (dd < bestDist) {
          bestDist = dd;
          best = i;
        }
      });
      pickKeyFrame(path.id, best);
    });
    views.showBar = prefs(app).infoBar;
    views.barExtras.push((bar, view) => barExtras(app, bar, view));
    const refresh = (): void => app.ui.refreshPanels();
    views.onChange.push(refresh);
    recorder.onChange.push(refresh);
    player.onChange.push(refresh);
  },
});
