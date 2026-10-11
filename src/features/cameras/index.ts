// Cameras: saved camera views (plan.cameras, read by the layout feature),
// the Camera tool (Chief Architect's Full Camera), perspective / orthographic
// / floor / isometric overviews, exterior elevations, cross sections and
// interior wall elevations (orthographic views with clip planes, poché and
// an earth fill below grade), recorded walkthrough videos (live recording,
// walkthrough paths, turntables), 360° panoramas and WebXR VR.
//
//   3D › Cameras   Camera tool, Save Camera View…, overviews
//   3D › Views     elevations, Section/Elevation and Wall Elevation tools, Exit View
//   3D › Record    recording, Walkthrough Path tool, playback, turntable
//   3D             Export 360° Panorama…, Enter VR
//   Toolbar group "Cameras", side panel "Cameras", layers cameras /
//   section-markers / walk-paths.

import './cameras.css';
import type { App } from '../../core/app';
import { registerCommand, registerDefaultsSection, registerFeature, registerPick3D } from '../../core/registry';
import { camerasOf, pathsOf, viewOf, type ElevationSide } from './data';
import './entities';
import { formatDuration, samplePath } from './math';
import { invalidateThumb } from './panel';
import { maxPanoramaWidth, panoramaOrigin, PANORAMA_SIZES, renderPanorama } from './panorama';
import { Player } from './playback';
import { Recorder, VIDEO_SIZES, type VideoSize } from './record';
import { runtime, setRuntime } from './runtime';
import { cameraDefaultFields, pathDefaultFields, sectionDefaultFields } from './tools';
import { CameraViews, sideName, type ActiveView } from './views';
import { VRSessionManager } from './vr';

// ---------------------------------------------------------------------------
// Per-user preferences for the dialogs (video size, panorama size...).

interface CameraPrefs {
  videoSize: VideoSize;
  panoSize: string;
  turntableSeconds: number;
  recordPath: boolean;
}

function prefs(app: App): CameraPrefs {
  const raw = (app.prefs.get('cameras') ?? {}) as Partial<CameraPrefs>;
  return { videoSize: raw.videoSize ?? 'view', panoSize: raw.panoSize ?? '4096', turntableSeconds: raw.turntableSeconds ?? 15, recordPath: raw.recordPath ?? true };
}

function setPrefs(app: App, p: Partial<CameraPrefs>): void {
  app.prefs.set('cameras', { ...prefs(app), ...p });
}

const rt = () => runtime();

// ---------------------------------------------------------------------------
// Commands: 3D › Cameras

async function saveView(app: App): Promise<void> {
  const r = rt();
  if (!r) return;
  if (r.vr.active) return;
  const name = (await app.ui.prompt('Save Camera View — name', r.views.defaultName()))?.trim();
  if (!name) return;
  const id = r.views.saveCurrent(name);
  invalidateThumb(id);
  app.ui.toast(`Saved camera view "${name}".`, 'success');
}

registerCommand({ id: 'cameras.save', label: 'Save Camera View…', menu: '3D/Cameras', order: 10, run: (app) => saveView(app) });
registerCommand({
  id: 'cameras.perspectiveOverview',
  label: 'Perspective Overview',
  menu: '3D/Cameras',
  order: 20,
  separator: true,
  run: () => rt()?.views.perspectiveOverview(),
});
registerCommand({
  id: 'cameras.orthoOverview',
  label: 'Orthographic Overview',
  menu: '3D/Cameras',
  order: 21,
  checked: () => rt()?.views.active?.kind === 'ortho-overview',
  run: () => rt()?.views.orthoOverview(),
});
registerCommand({
  id: 'cameras.floorOverview',
  label: 'Floor Overview',
  menu: '3D/Cameras',
  order: 22,
  checked: () => rt()?.views.active?.kind === 'floor-overview',
  run: () => rt()?.views.floorOverview(),
});
registerCommand({
  id: 'cameras.isometric',
  label: 'Isometric',
  menu: '3D/Cameras',
  order: 23,
  checked: () => rt()?.views.active?.kind === 'isometric',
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

// 3D › Views

const sides: ElevationSide[] = ['front', 'back', 'left', 'right'];
sides.forEach((side, i) => {
  const cap = sideName(side);
  registerCommand({
    id: `cameras.elevation${cap}`,
    label: `${cap} Elevation`,
    menu: '3D/Views',
    order: 101 + i,
    checked: () => {
      const a = rt()?.views.active;
      return a?.kind === 'elevation' && a.auto === side;
    },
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

// 3D › Record

registerCommand({
  id: 'cameras.recordStart',
  label: 'Start Recording',
  menu: '3D/Record',
  order: 201,
  enabled: () => !rt()?.recorder.active,
  run: (app) => {
    const r = rt();
    if (!r) return;
    if (r.recorder.start({ size: 'view' })) app.ui.toast('Recording the 3D view — orbit, walk or play a path. Stop saves the video.');
  },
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

async function playPathDialog(app: App): Promise<void> {
  const r = rt();
  if (!r) return;
  const paths = pathsOf(app.store.data);
  if (!paths.length) {
    const go = await app.ui.dialog({
      title: 'Play Walkthrough Path',
      body: 'There are no walkthrough paths yet. Draw one with 3D › Record › Walkthrough Path: click points along the route through the house, then double-click to finish.',
      buttons: [
        { id: 'cancel', label: 'Close' },
        { id: 'draw', label: 'Draw a Path', primary: true },
      ],
    });
    if (go === 'draw') app.setTool('walk-path');
    return;
  }
  const sel = app.selection.find((s) => s.type === 'walkpath')?.id;
  const p = prefs(app);
  const form = {
    pathId: sel && paths.some((x) => x.id === sel) ? sel : (paths.find((x) => x.levelId === app.levelId) ?? paths[0]).id,
    record: p.recordPath,
    size: p.videoSize,
  };
  const label = (id: string): string => {
    const x = paths.find((q) => q.id === id)!;
    const s = samplePath(x.points, { closed: !!x.closed });
    return `${x.name} — ${app.store.level(x.levelId)?.name ?? ''}, ${formatDuration(s.length / Math.max(x.speed, 1))}`;
  };
  const res = await app.ui.dialog({
    title: 'Play Walkthrough Path',
    width: '440px',
    sections: [
      {
        title: 'Walkthrough',
        fields: [
          { kind: 'select', label: 'Path', value: form.pathId, options: paths.map((x) => ({ value: x.id, label: label(x.id) })), set: (v) => (form.pathId = v) },
          { kind: 'checkbox', label: 'Record a video (WebM)', value: form.record, set: (v) => (form.record = v) },
          { kind: 'select', label: 'Video size', value: form.size, options: VIDEO_SIZES, set: (v) => (form.size = v as VideoSize) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'play', label: 'Play', primary: true },
    ],
  });
  if (res !== 'play') return;
  setPrefs(app, { recordPath: form.record, videoSize: form.size });
  r.player.playPath(form.pathId, { record: form.record, size: form.size });
}

registerCommand({ id: 'cameras.playPath', label: 'Play Walkthrough Path…', menu: '3D/Record', order: 241, run: (app) => playPathDialog(app) });

async function turntableDialog(app: App): Promise<void> {
  const r = rt();
  if (!r) return;
  const p = prefs(app);
  const form = { seconds: p.turntableSeconds, record: true, size: p.videoSize };
  const res = await app.ui.dialog({
    title: 'Record Turntable',
    width: '420px',
    body: (el) => {
      const t = document.createElement('p');
      t.className = 'muted';
      t.textContent = 'The camera orbits once around the model from the current overview height.';
      el.append(t);
    },
    sections: [
      {
        title: 'Turntable',
        fields: [
          { kind: 'number', label: 'Duration', value: form.seconds, min: 3, max: 300, step: 1, unit: 's', set: (v) => (form.seconds = v) },
          { kind: 'checkbox', label: 'Record a video (WebM)', value: form.record, set: (v) => (form.record = v) },
          { kind: 'select', label: 'Video size', value: form.size, options: VIDEO_SIZES, set: (v) => (form.size = v as VideoSize) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'go', label: 'Start', primary: true },
    ],
  });
  if (res !== 'go') return;
  setPrefs(app, { turntableSeconds: form.seconds, videoSize: form.size });
  r.player.turntable({ seconds: form.seconds, record: form.record, size: form.size });
}

registerCommand({ id: 'cameras.turntable', label: 'Record Turntable…', menu: '3D/Record', order: 242, run: (app) => turntableDialog(app) });
registerCommand({
  id: 'cameras.stopPlayback',
  label: 'Stop Playback',
  menu: '3D/Record',
  order: 243,
  enabled: () => !!rt()?.player.active,
  run: () => rt()?.player.stop(),
});

// 3D › Export 360° Panorama…, Enter VR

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
  const title = document.title.split(' — ')[0].replace(/[•*]/g, '').trim() || 'House';
  const saved = await app.files.save(`${title} 360.png`.replace(/[\\/:*?"<>|]/g, '-'), blob, [{ name: 'PNG image', extensions: ['png'] }]);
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
// Default Settings, 3D picking through clipped geometry

registerDefaultsSection({
  id: 'cameras',
  title: 'Cameras & Walkthroughs',
  order: 70,
  fields: (app) => [...cameraDefaultFields(app), ...sectionDefaultFields(app), ...pathDefaultFields(app)],
});

registerPick3D({
  id: 'cameras-clipped',
  pick: (_app, hit, e) => rt()?.views.pickClipped(hit, e) ?? false,
});

// ---------------------------------------------------------------------------
// Overlay bar controls for the active view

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
  if (view.camId) {
    const cam = camerasOf(app.store.data).find((c) => c.id === view.camId);
    if (cam && viewOf(cam) === 'section') {
      bar.append(
        barButton('Flip', 'Look the other way across the cut line', () => {
          app.store.commit((d) => {
            const c = camerasOf(d).find((x) => x.id === cam.id);
            if (c?.section) c.section.look = c.section.look === 1 ? -1 : 1;
          });
          r.views.open(cam.id);
        }),
      );
    }
    bar.append(
      barButton('Update View', 'Save the current position and zoom into this camera view', () => {
        r.views.updateFromView(view.camId!);
        invalidateThumb(view.camId!);
        app.ui.toast('Camera view updated.', 'success');
      }),
    );
  } else bar.append(barButton('Save View…', 'Save this view as a named camera view', () => app.runCommand('cameras.save')));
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
    views.barExtras.push((bar, view) => barExtras(app, bar, view));
    const refresh = (): void => app.ui.refreshPanels();
    views.onChange.push(refresh);
    recorder.onChange.push(refresh);
    player.onChange.push(refresh);
  },
});
