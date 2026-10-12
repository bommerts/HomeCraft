// Sun, sky and rendering for the 3D view (Chief Architect: 3D > Lighting /
// Sun Angles, Rendering Techniques, Physically Based ray tracing):
//   - the NOAA sun position from the plan's latitude/longitude/north angle and
//     a date, clock time, time zone and daylight saving setting
//     (PlanSettings.sun); shadows, sky light, colour and night follow it
//   - a generated (Preetham) sky with clouds and a starry night, or a plain backdrop
//   - sun studies: sunrise-to-sunset or through-the-year animation with a clock,
//     and hourly shadow image sheets
//   - rendering techniques: Standard, Clay, Glass House, Technical Illustration,
//     Line Drawing, Watercolor; ambient occlusion, bloom, exposure, tone mapping
//   - Physically Based rendering: progressive GPU path tracing (three-gpu-pathtracer)
//   - 3D > Save Image (PNG at view size, 2x, HD, 4K or custom)
//
// Menus: 3D > Sun, 3D > Rendering (> Technique), 3D > Save Image…
// Other features can read the current technique from
// app.view3d.scene.userData.renderTechnique and switch it with the
// 'rendering.technique.<id>' commands (ids in settings.ts TECHNIQUES, plus 'pbr').

import './rendering.css';
import type { App } from '../../core/app';
import { registerCommand, registerDefaultsSection, registerFeature } from '../../core/registry';
import { RenderingController, controller, setController } from './controller';
import { openRenderOptions, openSaveImage, openShadowImages, openSunSettings } from './dialogs';
import { TECHNIQUES, commitSun, renderOf, setRender, sunOf, today } from './settings';
import { formatUtcOffset } from './solar';
import { RENDER_BAR_PREF, RenderingUi } from './ui';

export { controller } from './controller';
export type { RenderSettings, TechniqueId } from './settings';

let ui: RenderingUi | null = null;

function rc(): RenderingController {
  const c = controller();
  if (!c) throw new Error('The 3D view is not ready yet.');
  return c;
}

const has3d = (app: App): boolean => !!app.view3d;

// ---------------------------------------------------------------- 3D > Sun

registerCommand({ id: 'rendering.sun.settings', label: 'Sun Settings…', menu: '3D/Sun', order: 60, run: (app) => openSunSettings(app, rc()) });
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
  run: (app) => {
    const n = new Date();
    commitSun(app, (d) => {
      d.settings.sun = { ...sunOf(d), date: today(), minutes: n.getHours() * 60 + n.getMinutes(), auto: true };
    });
  },
});
registerCommand({
  id: 'rendering.sun.sky',
  label: 'Generated Sky',
  menu: '3D/Sun',
  order: 64,
  separator: true,
  checked: (app) => renderOf(app.store.data).sky,
  run: (app) => setRender(app, { sky: !renderOf(app.store.data).sky }),
});
registerCommand({
  id: 'rendering.sun.nightLights',
  label: 'Interior Lights On After Sunset',
  menu: '3D/Sun',
  order: 65,
  checked: (app) => renderOf(app.store.data).nightLights,
  run: (app) => setRender(app, { nightLights: !renderOf(app.store.data).nightLights }),
});

// ---------------------------------------------------------------- 3D > Rendering

TECHNIQUES.forEach((t, i) =>
  registerCommand({
    id: `rendering.technique.${t.id}`,
    label: t.label,
    menu: '3D/Rendering/Technique',
    order: 70 + i,
    checked: (app) => !controller()?.pt.active && renderOf(app.store.data).technique === t.id,
    run: () => rc().setTechnique(t.id),
  }),
);
registerCommand({
  id: 'rendering.technique.pbr',
  label: 'Physically Based (Ray Trace)',
  menu: '3D/Rendering/Technique',
  order: 79,
  separator: true,
  checked: () => !!controller()?.pt.active,
  run: () => void rc().startRayTrace(),
});
registerCommand({
  id: 'rendering.raytrace',
  label: 'Ray Trace View',
  menu: '3D/Rendering',
  order: 80,
  checked: () => !!controller()?.pt.active,
  enabled: has3d,
  run: () => rc().toggleRayTrace(),
});
registerCommand({
  id: 'rendering.ao',
  label: 'Ambient Occlusion',
  menu: '3D/Rendering',
  order: 81,
  separator: true,
  checked: (app) => renderOf(app.store.data).ao,
  run: (app) => setRender(app, { ao: !renderOf(app.store.data).ao }),
});
registerCommand({
  id: 'rendering.bloom',
  label: 'Bloom',
  menu: '3D/Rendering',
  order: 82,
  checked: (app) => renderOf(app.store.data).bloom,
  run: (app) => setRender(app, { bloom: !renderOf(app.store.data).bloom }),
});
registerCommand({
  id: 'rendering.options',
  label: 'Rendering Options…',
  menu: '3D/Rendering',
  order: 83,
  separator: true,
  run: (app) => openRenderOptions(app, rc()),
});

// ---------------------------------------------------------------- 3D > Save Image

registerCommand({ id: 'rendering.saveImage', label: 'Save Image…', menu: '3D', order: 90, separator: true, run: (app) => openSaveImage(app, rc()) });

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
      { kind: 'button', label: 'Sun Settings…', run: () => void openSunSettings(app, rc()) },
    ];
  },
});

// ---------------------------------------------------------------- start-up

registerFeature({
  id: 'rendering',
  init(app) {
    const c = new RenderingController(app);
    setController(c);
    ui = new RenderingUi(app, c);
    // Debug handle for inspecting the renderer from the dev tools (like window.__app).
    if (import.meta.env.DEV) Object.assign(window, { __rendering: c });
  },
});

registerCommand({
  id: 'rendering.showBar',
  label: 'Rendering Toolbar in 3D Views',
  menu: '3D/Rendering',
  order: 90,
  description: 'Show a strip with the sun time, rendering technique and Ray Trace inside 3D views (off by default; the same commands are on the 3D toolbar and in the 3D menu).',
  checked: (app) => app.prefs.get(RENDER_BAR_PREF) === true,
  run: (app) => app.prefs.set(RENDER_BAR_PREF, app.prefs.get(RENDER_BAR_PREF) !== true),
});
