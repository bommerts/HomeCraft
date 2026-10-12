// Sun, sky and rendering for the 3D views (Chief Architect: 3D > Rendering
// Techniques, Camera View Options, Lighting; CAD > Sun Angle):
//   - every 3D view has its own Rendering Technique and options, Camera View
//     Options and sunlight (viewstate.ts); saved cameras keep theirs
//   - techniques: Standard, Vector View, Physically Based (GPU path tracing
//     with automatic exposure and denoising), Clay, Glass House, Technical
//     Illustration, Watercolor, Hand Drawn Lines, Duotone
//   - sunlight: the Generic Sun (plan date and time, a fixed angle, or
//     following the camera) or a Sun Angle; Toggle Sunlight, Move Sun / Moon
//   - Sun Angles with plan sun shadows (sunangle.ts)
//   - Camera View Options: shadows, hidden camera-facing walls, Cross Section
//     Slider, Depth Cue, backdrops, depth of field, ambient occlusion, bloom
//   - sun studies and shadow study image sheets; Export Picture
//
// Other features can read the current technique from
// app.view3d.scene.userData.renderTechnique and switch it with the
// 'rendering.technique.<id>' commands (ids in settings.ts TECHNIQUES).

import './rendering.css';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { commands, registerCommand, registerDefaultsSection, registerDrawer, registerFeature } from '../../core/registry';
import { camerasOf, viewOf } from '../cameras/data';
import { cameraLevel } from '../cameras/entities';
import { runtime } from '../cameras/runtime';
import { ACTIVE, INK, symbolScale } from '../cameras/symbols';
import { installAlternateCameras } from './alternate';
import { importBackdrop } from './backdrop';
import { RenderingController, controller, setController } from './controller';
import { openAdjustSunlight, openBackdrop, openDepthCue, openExportPicture, openRenderOptions, openShadowImages, openSunDateTime, planNow } from './dialogs';
import {
  TECHNIQUES,
  commitSun,
  cycleTechnique,
  renderOf,
  setRenderDefaults,
  sunOf,
  techniqueDefaultsOf,
  techniqueInfo,
  type TechniqueDefaults,
  type TechniqueId,
} from './settings';
import { formatUtcOffset } from './solar';
import { SUN_ANGLE_ICON, startShadowUpdates } from './sunangle';
import { DragModes } from './sunmove';
import { RENDER_BAR_PREF, RenderingUi } from './ui';
import { viewClassOf } from './viewstate';

export { controller } from './controller';
export type { RenderSettings, TechniqueId } from './settings';

let ui: RenderingUi | null = null;
let drags: DragModes | null = null;

function rc(): RenderingController {
  const c = controller();
  if (!c) throw new Error('The 3D view is not ready yet.');
  return c;
}

const has3d = (app: App): boolean => !!app.view3d;
const live = (): RenderingController | null => controller();

/** A 3D view is showing (or the renderer is live behind the plan). */
function is3dView(app: App): boolean {
  const k = app.views?.active.kind;
  return !k || (k !== 'plan' && k !== 'layout' && k !== 'materials-list' && k !== 'workspace') || !!live()?.views.live.tabId;
}

const TOGGLE_ICON = (path: string): string =>
  `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${path}</svg>`;

// ---------------------------------------------------------------- 3D > Lighting

registerCommand({
  id: 'rendering.sun.settings',
  label: 'Adjust Sunlight…',
  menu: '3D/Sun',
  order: 60,
  description: 'Choose the sunlight of the active 3D view: the Generic Sun (intensity, color, angle or the plan date and time) or a Sun Angle.',
  run: (app) => openAdjustSunlight(app, rc()),
});
registerCommand({
  id: 'rendering.sun.dateTime',
  label: 'Sun Date, Time and Location…',
  menu: '3D/Sun',
  order: 60.5,
  description: "The plan's location, time zone and the date and time of the Generic Sun.",
  run: (app) => openSunDateTime(app, rc()),
});
registerCommand({
  id: 'rendering.sun.study',
  label: 'Sun Study…',
  menu: '3D/Sun',
  order: 61,
  checked: () => !!ui?.studyOpen,
  run: () => ui?.toggleStudy(),
});
registerCommand({ id: 'rendering.sun.images', label: 'Save Shadow Study Images…', menu: '3D/Sun', order: 62, run: (app) => openShadowImages(app, rc()) });
registerCommand({
  id: 'rendering.sun.now',
  label: 'Set Sun to Current Date and Time',
  menu: '3D/Sun',
  order: 63,
  description: "Sets the Generic Sun to the current date and time at the plan's location (its time zone and daylight saving time).",
  run: (app) => {
    // The current instant at the plan's location, not the computer's own clock.
    const n = planNow(app);
    commitSun(app, (d) => {
      d.settings.sun = { ...sunOf(d), date: n.date, minutes: n.minutes, auto: true };
    });
    const c = live();
    if (c && (c.settings.sunSource !== 'generic' || c.settings.sunMode !== 'time')) c.set({ sunSource: 'generic', sunMode: 'time', sunFollowsCamera: false });
  },
});
registerCommand({
  id: 'rendering.sun.toggle',
  label: 'Toggle Sunlight',
  menu: '3D/Sun',
  order: 63.5,
  description: 'Turn the sun (and its daylight) off in the active view: night, lit by the moon and the interior lights.',
  icon: TOGGLE_ICON('<circle cx="10" cy="10" r="3.6" fill="#f5c542" stroke="#c77d0a"/><path d="M10 2.5v2M10 15.5v2M2.5 10h2M15.5 10h2M4.7 4.7l1.4 1.4M13.9 13.9l1.4 1.4M4.7 15.3l1.4-1.4M13.9 6.1l1.4-1.4" stroke="#c77d0a"/>'),
  enabled: is3dView,
  checked: () => live()?.settings.sunlight ?? true,
  run: () => rc().set({ sunlight: !rc().settings.sunlight }),
});
registerCommand({
  id: 'rendering.sun.move',
  label: 'Move Sun',
  menu: '3D/Sun',
  order: 63.6,
  description: 'Drag in the 3D view to move the Generic Sun across the sky (Ctrl+click puts it where you click).',
  icon: TOGGLE_ICON('<circle cx="7" cy="7" r="3.2" fill="#f5c542" stroke="#c77d0a"/><path d="M10 12l6 6M16 12.5V18h-5.5" stroke="#3b4a5e"/>'),
  enabled: is3dView,
  checked: () => drags?.mode === 'sun',
  run: () => drags?.toggle('sun'),
});
registerCommand({
  id: 'rendering.moon.move',
  label: 'Move Moon',
  menu: '3D/Sun',
  order: 63.7,
  description: 'Drag in the 3D view to move the moon (seen when the sunlight is off or the sun is down).',
  icon: TOGGLE_ICON('<path d="M10.5 3.5a5 5 0 1 0 4 8a4.2 4.2 0 0 1-4-8z" fill="#c9d4ee" stroke="#4a5d8c"/><path d="M11 13l5 5M16 13.5V18h-4.5" stroke="#3b4a5e"/>'),
  enabled: is3dView,
  checked: () => drags?.mode === 'moon',
  run: () => drags?.toggle('moon'),
});
registerCommand({
  id: 'rendering.sun.nightLights',
  label: 'Interior Lights On After Sunset',
  menu: '3D/Sun',
  order: 65,
  checked: (app) => renderOf(app.store.data).nightLights,
  run: (app) => setRenderDefaults(app, { nightLights: !renderOf(app.store.data).nightLights }),
});

// ---------------------------------------------------------------- 3D > Rendering Techniques

const techniqueIcon = (letter: string): string =>
  `<svg viewBox="0 0 20 20"><path d="M3 9.5 10 3.5l7 6V17H3z" fill="#fbf8f1" stroke="#3b4a5e" stroke-width="1.2" stroke-linejoin="round"/><text x="10" y="15.3" text-anchor="middle" font-size="7" font-weight="700" font-family="Segoe UI, sans-serif" fill="#3b4a5e">${letter}</text></svg>`;

TECHNIQUES.forEach((t, i) =>
  registerCommand({
    id: `rendering.technique.${t.id}`,
    label: t.label,
    menu: '3D/Rendering/Technique',
    order: 70 + i * 0.1,
    description: t.id === 'pbr' ? 'Physically Based: GPU ray tracing of the active view (perspective views only).' : `Show the active 3D view with the ${t.label} rendering technique.`,
    ...(t.id === 'handdrawn' || t.id === 'duotone' ? { icon: techniqueIcon(t.letter) } : {}),
    checked: () => live()?.settings.technique === t.id,
    enabled: t.id === 'pbr' ? () => live()?.pbrAllowed() ?? true : undefined,
    run: () => rc().setTechnique(t.id),
  }),
);
registerCommand({
  id: 'rendering.technique.next',
  label: 'Next Rendering Technique',
  menu: '3D/Rendering/Technique',
  order: 71,
  separator: true,
  icon: TOGGLE_ICON('<path d="M3 9.5 10 3.5l7 6V17H3z" stroke="#3b4a5e"/><path d="M8 11h5M11 8.5l2.5 2.5L11 13.5" stroke="#0a64ff"/>'),
  run: () => {
    const c = rc();
    c.setTechnique(cycleTechnique(c.technique, 1, (id) => id !== 'pbr' || c.pbrAllowed()));
  },
});
registerCommand({
  id: 'rendering.technique.prev',
  label: 'Previous Rendering Technique',
  menu: '3D/Rendering/Technique',
  order: 71.1,
  icon: TOGGLE_ICON('<path d="M3 9.5 10 3.5l7 6V17H3z" stroke="#3b4a5e"/><path d="M12 11H7M9 8.5 6.5 11 9 13.5" stroke="#0a64ff"/>'),
  run: () => {
    const c = rc();
    c.setTechnique(cycleTechnique(c.technique, -1, (id) => id !== 'pbr' || c.pbrAllowed()));
  },
});
// "Ray Trace View" (older plans and features): Physically Based in the active view. No check
// mark of its own: Physically Based is a technique of the view, not a separate ray trace window.
registerCommand({
  id: 'rendering.raytrace',
  label: 'Ray Trace View',
  menu: '3D/Rendering',
  order: 80,
  enabled: (app) => has3d(app) && (live()?.pbrAllowed() ?? true),
  run: () => {
    const c = rc();
    c.setTechnique(c.technique === 'pbr' ? 'standard' : 'pbr');
  },
});
registerCommand({
  id: 'rendering.options',
  label: 'Rendering Technique Options…',
  menu: '3D/Rendering',
  order: 83,
  separator: true,
  run: (app) => openRenderOptions(app, rc()),
});

// ---------------------------------------------------------------- 3D > Camera View Options

registerCommand({
  id: 'view3d.shadows',
  label: 'Toggle Shadows',
  menu: '3D/Rendering',
  order: 80.5,
  description: 'Turn sun and light shadows on or off in the active 3D view.',
  icon: TOGGLE_ICON('<path d="M4 15.5h12" stroke="#7d8a9c"/><path d="M6 15.5 9 9l5 6.5z" fill="#3b4a5e" fill-opacity=".35" stroke="#3b4a5e"/><circle cx="14.5" cy="5" r="2.2" fill="#f5c542" stroke="#c77d0a"/>'),
  enabled: is3dView,
  checked: () => live()?.settings.shadows ?? true,
  run: () => rc().set({ shadows: !rc().settings.shadows }),
});
registerCommand({
  id: 'rendering.reflections',
  label: 'Toggle Reflections',
  menu: '3D/Rendering',
  order: 80.55,
  description: 'Turn reflections in mirrors on or off in the active view (perspective views in Standard, Watercolor and Duotone; Physically Based traces its own).',
  enabled: is3dView,
  checked: () => live()?.settings.reflections ?? true,
  run: () => rc().set({ reflections: !rc().settings.reflections }),
});
registerCommand({
  id: 'view3d.hideFacingWalls',
  label: 'Hide Camera-Facing Exterior Walls',
  menu: '3D/Rendering',
  order: 80.6,
  description: 'From outside, remove the exterior walls (with their doors, windows and wall cabinets) that face the camera, to see into the rooms.',
  icon: TOGGLE_ICON('<path d="M3 16V8l7-5 7 5v8z" stroke="#3b4a5e" stroke-dasharray="2 2"/><path d="M6 16v-5h8v5" stroke="#3b4a5e"/><path d="M2 3l16 14" stroke="#c42b1c"/>'),
  enabled: is3dView,
  checked: () => live()?.settings.hideFacingWalls ?? false,
  run: () => rc().set({ hideFacingWalls: !rc().settings.hideFacingWalls }),
});
registerCommand({
  id: 'rendering.depthCue',
  label: 'Depth Cue…',
  menu: '3D/Rendering',
  order: 80.7,
  description: 'Fade distant surfaces in the active view, as if in fog.',
  enabled: is3dView,
  checked: () => live()?.settings.depthCue ?? false,
  run: (app) => openDepthCue(app, rc()),
});
registerCommand({
  id: 'rendering.slider',
  label: 'Cross Section Slider…',
  menu: '3D/Rendering',
  order: 80.8,
  description: 'Slide cutting planes through the model in the active camera view or overview.',
  icon: TOGGLE_ICON('<path d="M3 9.5 10 3.5l7 6V17H3z" stroke="#3b4a5e"/><path d="M11.5 2v16" stroke="#c42b1c" stroke-width="1.6"/><path d="M11.5 9.5H17V17h-5.5z" fill="#30343b"/>'),
  enabled: is3dView,
  checked: () => !!ui?.sliderOpen || !!(live()?.settings.sliceX || live()?.settings.sliceY || live()?.settings.sliceZ),
  run: () => ui?.toggleSlider(),
});
registerCommand({
  id: 'rendering.denoise',
  label: 'Denoise View',
  menu: '3D/Rendering',
  order: 80.9,
  description: 'Denoise the Physically Based (ray traced) view while it gathers samples.',
  enabled: () => live()?.settings.technique === 'pbr',
  checked: () => !!live()?.settings.ptDenoise,
  run: () => rc().set({ ptDenoise: !rc().settings.ptDenoise }),
});
registerCommand({
  id: 'rendering.backdrop.rotate',
  label: 'Rotate Spherical Backdrop',
  menu: '3D/Rendering',
  order: 80.95,
  description: 'Drag left or right in the view to turn its spherical backdrop.',
  enabled: is3dView,
  checked: () => drags?.mode === 'backdrop',
  run: () => drags?.toggle('backdrop'),
});
registerCommand({
  id: 'rendering.handDrawnOnTop',
  label: 'Toggle Hand Drawn Lines on Top',
  menu: '3D/Rendering',
  order: 80.97,
  description: 'Hand drawn edge lines over Standard, Clay, Watercolor and Duotone views.',
  enabled: is3dView,
  checked: () => !!live()?.settings.handDrawnOnTop,
  run: () => rc().set({ handDrawnOnTop: !rc().settings.handDrawnOnTop }),
});
registerCommand({
  id: 'rendering.ao',
  label: 'Ambient Occlusion',
  menu: '3D/Rendering',
  order: 81,
  separator: true,
  checked: () => !!live()?.settings.ao,
  run: () => rc().set({ ao: !rc().settings.ao }),
});
registerCommand({
  id: 'rendering.bloom',
  label: 'Bloom',
  menu: '3D/Rendering',
  order: 82,
  checked: () => !!live()?.settings.bloom,
  run: () => rc().set({ bloom: !rc().settings.bloom }),
});
registerCommand({
  id: 'rendering.sun.sky',
  label: 'Generated Sky',
  menu: '3D/Rendering',
  order: 82.5,
  checked: () => live()?.settings.backdrop === 'sky',
  run: () => rc().set({ backdrop: rc().settings.backdrop === 'sky' ? 'color' : 'sky' }),
});
registerCommand({
  id: 'rendering.backdrop',
  label: 'Backdrop and Depth of Field…',
  menu: '3D/Rendering',
  order: 82.6,
  description: 'The backdrop of the active view (generated sky, a color or an imported image) and its depth of field.',
  enabled: is3dView,
  run: (app) => openBackdrop(app, rc()),
});
registerCommand({
  id: 'rendering.importBackdrop',
  label: 'Import Backdrop…',
  menu: 'File/Import',
  order: 66,
  description: 'Add a picture or a 360° (.hdr) panorama to the plan as a backdrop for 3D views.',
  run: async (app) => {
    const id = await importBackdrop(app);
    if (!id) return;
    const c = live();
    if (c && is3dView(app)) c.set({ backdrop: 'image', backdropImage: id });
    app.ui.toast('Backdrop imported. Choose it for any view in 3D > Camera View Options > Backdrop.', 'success');
  },
});

// ---------------------------------------------------------------- Export Picture

registerCommand({ id: 'rendering.saveImage', label: 'Export Picture…', menu: '3D', order: 90, separator: true, run: (app) => openExportPicture(app, rc()) });

// ---------------------------------------------------------------- Default Settings

registerDefaultsSection({
  id: 'sun',
  title: 'Sun and Time Zone',
  order: 41,
  fields: (app) => {
    const sun = sunOf(app.store.data);
    const offsets: number[] = [];
    for (let h = -12; h <= 14; h += 0.5) offsets.push(h);
    if (!offsets.includes(sun.utcOffset)) offsets.push(sun.utcOffset);
    offsets.sort((a, b) => a - b);
    return [
      {
        kind: 'select',
        label: 'Time zone',
        value: String(sun.utcOffset),
        options: offsets.map((o) => ({ value: String(o), label: formatUtcOffset(o) })),
        set: (v) => commitSun(app, (d) => (d.settings.sun = { ...sunOf(d), utcOffset: Number(v) })),
      },
      {
        kind: 'checkbox',
        label: 'Observe daylight saving time',
        value: sun.dst,
        set: (v) => commitSun(app, (d) => (d.settings.sun = { ...sunOf(d), dst: v })),
      },
      { kind: 'button', label: 'Sun Date, Time and Location…', run: () => void openSunDateTime(app, rc()) },
    ];
  },
});

registerDefaultsSection({
  id: 'rendering-techniques',
  title: 'Rendering Techniques',
  order: 42,
  fields: (app) => {
    const t = techniqueDefaultsOf(app.store.data);
    const opts = TECHNIQUES.map((x) => ({ value: x.id, label: x.label }));
    const field = (label: string, key: keyof TechniqueDefaults): { kind: 'select'; label: string; value: string; options: typeof opts; set: (v: string) => void } => ({
      kind: 'select',
      label,
      value: t[key],
      options: opts,
      set: (v) => setRenderDefaults(app, { techniques: { [key]: v as TechniqueId } }),
    });
    return [
      field('Full Cameras', 'camera'),
      field('Full Cameras (Alternate)', 'cameraAlt'),
      field('Overviews', 'overview'),
      field('Overviews (Alternate)', 'overviewAlt'),
      field('Cross Sections / Elevations', 'elevation'),
      field('Cross Sections / Elevations (Alternate)', 'elevationAlt'),
      { kind: 'info', label: 'Alternate', value: 'Right-click and drag with a camera tool to create the view with its Alternate technique.' },
    ];
  },
});

// ---------------------------------------------------------------- plan camera symbols

/** Chief shows the camera's technique letter in its plan symbol (S, V, Ph, C, G, T, W, H, D). */
function drawTechniqueLetters(app: App, d: DrawingBuilder, levelId: string, zoom: number): void {
  const c = live();
  if (!c) return;
  const views = runtime()?.views;
  for (const cam of camerasOf(app.store.data)) {
    if (cam.kind !== 'perspective' || viewOf(cam) !== 'camera') continue;
    const lv = cameraLevel(cam);
    if (lv !== undefined && lv !== levelId) continue;
    const r = c.views.cameraSettings(cam.id, viewClassOf('camera'));
    const s = symbolScale(zoom);
    const dx = cam.target.x - cam.position.x;
    const dy = cam.target.z - cam.position.z;
    const len = Math.hypot(dx, dy);
    const f = len > 1e-6 ? { x: dx / len, y: dy / len } : { x: 1, y: 0 };
    // The middle of the camera body (see cameras/symbols.ts drawCamera).
    const at = { x: cam.position.x - f.x * 12.5 * s, y: cam.position.z - f.y * 12.5 * s };
    const letter = techniqueInfo(r.technique).letter;
    const active = !!views?.isActive(cam.id);
    d.with({ layer: 'cameras', ref: null }, () => d.text(at, letter, { size: (letter.length > 1 ? 3.6 : 4.4) * s, bold: true, color: active ? ACTIVE : INK }));
  }
}

registerDrawer({
  id: 'rendering-camera-technique',
  order: 91,
  draw(app, d, level, opts) {
    if (opts.ghost || opts.print) return;
    drawTechniqueLetters(app, d, level.id, opts.zoom);
  },
});

// ---------------------------------------------------------------- start-up

registerFeature({
  id: 'rendering',
  init(app) {
    const c = new RenderingController(app);
    setController(c);
    ui = new RenderingUi(app, c);
    drags = new DragModes(app, c);
    startShadowUpdates(app);
    // Right-drag with a camera tool: a view with the Alternate Rendering Technique.
    installAlternateCameras(app, c);
    // Technique letters in the plan's camera symbols follow the views.
    c.onChange(() => app.editor?.invalidate?.());
    // One Export Picture dialog for 3D views: the 3D toolbar's button and File > Export > Export Picture.
    const old = commands.get('cad.export3dImage');
    if (old) registerCommand({ ...old, label: 'Export Picture…', run: (a) => openExportPicture(a, rc()) });
    // Debug handle for inspecting the renderer from the dev tools (like window.__app).
    if (import.meta.env.DEV) Object.assign(window, { __rendering: c });
  },
});

registerCommand({
  id: 'rendering.showBar',
  label: 'Rendering Toolbar in 3D Views',
  menu: '3D/Rendering',
  order: 90,
  description: 'Show a strip with the sun time, rendering technique and Export Picture inside 3D views (off by default; the same commands are on the 3D toolbar and in the 3D menu).',
  checked: (app) => app.prefs.get(RENDER_BAR_PREF) === true,
  run: (app) => app.prefs.set(RENDER_BAR_PREF, app.prefs.get(RENDER_BAR_PREF) !== true),
});

export { SUN_ANGLE_ICON };
