// Dialogs: Sun Settings, Rendering Options, Save Image and shadow-study
// image sheets, plus a small progress overlay for long renders.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Field } from '../../core/registry';
import { CITIES, cityAt, cityByName } from './cities';
import type { RenderingController } from './controller';
import { TECHNIQUES, commitSun, renderOf, setRender, sunOf, today, type TechniqueId } from './settings';
import {
  clockSunTimes,
  compassName,
  formatClock,
  formatDate,
  formatDateLabel,
  formatUtcOffset,
  isDstInEffect,
  parseDate,
  sunPositionFor,
  type SunSettings,
} from './solar';
import { hourlyTimes } from './study';

const h24 = (app: App): boolean => ['mm', 'cm', 'm'].includes(String(app.prefs.get('units')));

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Keys typed into dialog widgets must not reach the plan editor. */
function stopKeys(e: HTMLElement): void {
  e.addEventListener('keydown', (ev) => {
    if (ev.key !== 'Enter' && ev.key !== 'Escape') ev.stopPropagation();
  });
}

function numberInput(value: number, step: number, onChange: (v: number) => void, min?: number, max?: number): HTMLInputElement {
  const i = el('input', 'fld-input rnd-num');
  i.type = 'number';
  i.step = String(step);
  if (min !== undefined) i.min = String(min);
  if (max !== undefined) i.max = String(max);
  i.value = String(value);
  stopKeys(i);
  i.addEventListener('change', () => {
    const v = Number(i.value);
    if (!Number.isFinite(v) || (min !== undefined && v < min) || (max !== undefined && v > max)) {
      i.classList.add('invalid');
      setTimeout(() => i.classList.remove('invalid'), 700);
      return;
    }
    onChange(v);
  });
  return i;
}

const UTC_OFFSETS = [
  -12, -11, -10, -9.5, -9, -8, -7, -6, -5, -4, -3.5, -3, -2, -1, 0, 1, 2, 3, 3.5, 4, 4.5, 5, 5.5, 5.75, 6, 6.5, 7, 8, 9, 9.5, 10, 10.5, 11, 12, 12.75, 13, 14,
];

const SEASONS = [
  { label: 'Mar 20', m: 3, d: 20, title: 'March equinox' },
  { label: 'Jun 21', m: 6, d: 21, title: 'June solstice' },
  { label: 'Sep 22', m: 9, d: 22, title: 'September equinox' },
  { label: 'Dec 21', m: 12, d: 21, title: 'December solstice' },
];

/** Plan name for saved files. */
export function planName(app: App): string {
  const path = app.filePath;
  if (path) return path.split(/[\\/]/).pop()!.replace(/\.(house|json)$/i, '');
  const t = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
  return t && t !== 'Untitled' ? t : 'House';
}

// ---------------------------------------------------------------------------
// Sun Settings

interface SunDraft {
  latitude: number;
  longitude: number;
  northAngle: number;
  sun: SunSettings;
}

export async function openSunSettings(app: App, rc: RenderingController): Promise<void> {
  const s = app.store.data.settings;
  const draft: SunDraft = { latitude: s.latitude, longitude: s.longitude, northAngle: s.northAngle, sun: { ...sunOf(app.store.data) } };
  let refresh = (): void => {};
  const update = (): void => {
    rc.sun.preview({ latitude: draft.latitude, longitude: draft.longitude, northAngle: draft.northAngle, sun: draft.sun });
    refresh();
  };
  const result = await app.ui.dialog({
    title: 'Sun Settings',
    width: '520px',
    body: (body) => {
      const root = el('div', 'rnd-dialog');
      body.append(root);
      stopKeys(root);

      // ------------------------------------------------ location
      const loc = el('fieldset');
      loc.append(el('legend', '', 'Location'));
      const lg = el('div', 'rnd-grid');
      loc.append(lg);

      const city = el('select', 'fld-input');
      const custom = el('option', '', 'Custom location');
      custom.value = '';
      city.append(custom);
      const regions = [...new Set(CITIES.map((c) => c.region))];
      for (const r of regions) {
        const g = el('optgroup');
        g.label = r;
        for (const c of CITIES.filter((x) => x.region === r)) {
          const o = el('option', '', c.name);
          o.value = c.name;
          g.append(o);
        }
        city.append(g);
      }
      const lat = numberInput(draft.latitude, 0.01, (v) => {
        draft.latitude = v;
        draft.sun.city = undefined;
        update();
      }, -90, 90);
      const lon = numberInput(draft.longitude, 0.01, (v) => {
        draft.longitude = v;
        draft.sun.city = undefined;
        update();
      }, -180, 180);
      const tz = el('select', 'fld-input');
      for (const o of UTC_OFFSETS) {
        const opt = el('option', '', formatUtcOffset(o));
        opt.value = String(o);
        tz.append(opt);
      }
      const dstWrap = el('label', 'rnd-radio');
      const dst = el('input');
      dst.type = 'checkbox';
      const dstNote = el('span', 'muted');
      dstWrap.append(dst, el('span', '', 'Observe daylight saving time'), dstNote);
      const north = numberInput(draft.northAngle, 1, (v) => {
        draft.northAngle = ((v % 360) + 360) % 360;
        update();
      });
      city.addEventListener('change', () => {
        const c = cityByName(city.value);
        if (c) {
          draft.latitude = c.latitude;
          draft.longitude = c.longitude;
          draft.sun.utcOffset = c.utcOffset;
          draft.sun.dst = c.dst;
          draft.sun.city = c.name;
        } else draft.sun.city = undefined;
        update();
      });
      tz.addEventListener('change', () => {
        draft.sun.utcOffset = Number(tz.value);
        update();
      });
      dst.addEventListener('change', () => {
        draft.sun.dst = dst.checked;
        update();
      });
      const row = (label: string, ...w: HTMLElement[]): void => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        lg.append(l, box);
      };
      row('City', city);
      row('Latitude', lat, el('span', 'muted', '° (north +, south −)'));
      row('Longitude', lon, el('span', 'muted', '° (east +, west −)'));
      row('Time zone', tz);
      row('', dstWrap);
      row('North', north, el('span', 'muted', '° clockwise from plan up'));

      // ------------------------------------------------ date and time
      const dt = el('fieldset');
      dt.append(el('legend', '', 'Date and Time'));
      const modeRow = el('div', 'rnd-inline');
      const mkRadio = (label: string, auto: boolean): HTMLInputElement => {
        const w = el('label', 'rnd-radio');
        const r = el('input');
        r.type = 'radio';
        r.name = 'rnd-sun-mode';
        r.checked = draft.sun.auto === auto;
        r.addEventListener('change', () => {
          if (!r.checked) return;
          draft.sun.auto = auto;
          update();
        });
        w.append(r, el('span', '', label));
        modeRow.append(w);
        return r;
      };
      mkRadio('Sun angle from location, date and time', true);
      mkRadio('Fixed sun angle', false);
      dt.append(modeRow);
      const tg = el('div', 'rnd-grid');
      tg.style.marginTop = '8px';
      dt.append(tg);
      const timeRows: HTMLElement[] = [];
      const fixedRows: HTMLElement[] = [];
      const trow = (label: string, list: HTMLElement[], ...w: HTMLElement[]): void => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        tg.append(l, box);
        list.push(l, box);
      };
      const date = el('input');
      date.type = 'date';
      stopKeys(date);
      date.addEventListener('change', () => {
        if (!parseDate(date.value)) return;
        draft.sun.date = date.value;
        update();
      });
      const quickDates = el('div', 'rnd-quick');
      const todayBtn = el('button', '', 'Today');
      todayBtn.type = 'button';
      todayBtn.addEventListener('click', () => {
        draft.sun.date = today();
        update();
      });
      quickDates.append(todayBtn);
      for (const q of SEASONS) {
        const b = el('button', '', q.label);
        b.type = 'button';
        b.title = q.title;
        b.addEventListener('click', () => {
          const y = parseDate(draft.sun.date)?.y ?? new Date().getFullYear();
          draft.sun.date = formatDate({ y, m: q.m, d: q.d });
          update();
        });
        quickDates.append(b);
      }
      const slider = el('input');
      slider.type = 'range';
      slider.min = '0';
      slider.max = '1439';
      slider.step = '1';
      const timeLabel = el('span', 'rnd-strong');
      slider.addEventListener('input', () => {
        draft.sun.minutes = Number(slider.value);
        update();
      });
      const quickTimes = el('div', 'rnd-quick');
      const qt = (label: string, fn: () => number | null): void => {
        const b = el('button', '', label);
        b.type = 'button';
        b.addEventListener('click', () => {
          const m = fn();
          if (m === null) return;
          draft.sun.minutes = Math.round(Math.max(0, Math.min(1439, m)));
          update();
        });
        quickTimes.append(b);
      };
      const times = (): ReturnType<typeof clockSunTimes> => clockSunTimes(draft.sun, draft);
      qt('Sunrise', () => times().sunrise);
      qt('9 AM', () => 9 * 60);
      qt('Solar noon', () => times().noon);
      qt('3 PM', () => 15 * 60);
      qt('Sunset', () => times().sunset);
      qt('Now', () => {
        const n = new Date();
        draft.sun.date = today();
        return n.getHours() * 60 + n.getMinutes();
      });
      trow('Date', timeRows, date, quickDates);
      trow('Time', timeRows, slider, timeLabel);
      trow('', timeRows, quickTimes);
      const az = numberInput(draft.sun.azimuth ?? 225, 1, (v) => {
        draft.sun.azimuth = ((v % 360) + 360) % 360;
        update();
      });
      const alt = numberInput(draft.sun.elevation ?? 45, 1, (v) => {
        draft.sun.elevation = v;
        update();
      }, -90, 90);
      trow('Direction', fixedRows, az, el('span', 'muted', '° from north (90 = east)'));
      trow('Altitude', fixedRows, alt, el('span', 'muted', '° above the horizon'));

      // ------------------------------------------------ solar angles
      const info = el('fieldset');
      info.append(el('legend', '', 'Solar Angles'));
      const grid = el('div', 'rnd-info');
      info.append(grid);
      const cell = (k: string): HTMLElement => {
        const c = el('div');
        const v = el('div', 'v');
        c.append(el('div', 'k', k), v);
        grid.append(c);
        return v;
      };
      const vAlt = cell('Altitude');
      const vAz = cell('Direction');
      const vDay = cell('Day length');
      const vRise = cell('Sunrise');
      const vNoon = cell('Solar noon');
      const vSet = cell('Sunset');

      root.append(loc, dt, info);

      refresh = (): void => {
        const fmt = (m: number | null): string => (m === null ? '—' : formatClock(m, h24(app)));
        city.value = draft.sun.city && cityByName(draft.sun.city) ? draft.sun.city : cityAt(draft.latitude, draft.longitude)?.name ?? '';
        lat.value = String(Math.round(draft.latitude * 10000) / 10000);
        lon.value = String(Math.round(draft.longitude * 10000) / 10000);
        tz.value = String(draft.sun.utcOffset);
        if (tz.value === '') {
          const opt = el('option', '', formatUtcOffset(draft.sun.utcOffset));
          opt.value = String(draft.sun.utcOffset);
          tz.append(opt);
          tz.value = opt.value;
        }
        dst.checked = draft.sun.dst;
        dstNote.textContent = draft.sun.dst ? (isDstInEffect(draft.sun.date, draft.latitude, draft.longitude) ? '— in effect on this date' : '— not in effect on this date') : '';
        north.value = String(Math.round(draft.northAngle * 100) / 100);
        date.value = draft.sun.date;
        slider.value = String(draft.sun.minutes);
        timeLabel.textContent = formatClock(draft.sun.minutes, h24(app));
        for (const e of timeRows) e.classList.toggle('is-disabled', !draft.sun.auto);
        for (const e of fixedRows) e.classList.toggle('is-disabled', draft.sun.auto);
        const p = sunPositionFor(draft.sun, draft);
        vAlt.textContent = `${p.elevation.toFixed(1)}°${p.elevation < 0 ? ' (below horizon)' : ''}`;
        vAz.textContent = `${p.azimuth.toFixed(1)}° ${compassName(p.azimuth)}`;
        const t = times();
        vRise.textContent = t.polar === 'day' ? 'Midnight sun' : t.polar === 'night' ? 'Polar night' : fmt(t.sunrise);
        vSet.textContent = t.polar ? '—' : fmt(t.sunset);
        vNoon.textContent = fmt(t.noon);
        const dl = Math.round(t.dayLength);
        vDay.textContent = `${Math.floor(dl / 60)} h ${String(dl % 60).padStart(2, '0')} min`;
      };
      update();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  rc.sun.preview(null);
  if (result !== 'ok') return;
  commitSun(app, (d) => {
    d.settings.latitude = draft.latitude;
    d.settings.longitude = draft.longitude;
    d.settings.northAngle = draft.northAngle;
    const sun = { ...draft.sun };
    if (!sun.city) delete sun.city;
    d.settings.sun = sun;
  });
}

// ---------------------------------------------------------------------------
// Rendering Options

/** A labelled colour swatch laid out like the other property rows. */
function colorField(label: string, value: string, set: (v: string) => void): Field {
  return {
    kind: 'custom',
    render(box) {
      const row = el('div', 'fld');
      const input = el('input', 'rnd-color');
      input.type = 'color';
      input.value = value;
      input.addEventListener('input', () => set(input.value));
      row.append(el('label', 'fld-label', label), input);
      box.append(row);
    },
  };
}

export async function openRenderOptions(app: App, rc: RenderingController): Promise<void> {
  const r = renderOf(app.store.data);
  const set = (patch: Parameters<typeof setRender>[1]): void => setRender(app, patch);
  const pct = (v: number): number => Math.round(v * 100);
  const sections: { title: string; fields: Field[]; collapsed?: boolean }[] = [
    {
      title: 'Technique',
      fields: [
        {
          kind: 'select',
          label: 'Rendering technique',
          value: r.technique,
          options: TECHNIQUES.map((t) => ({ value: t.id, label: t.label })),
          set: (v) => rc.setTechnique(v as TechniqueId),
        },
        { kind: 'number', label: 'Edge line thickness', value: r.lineWidth, min: 0.5, max: 6, step: 0.25, unit: 'px', set: (v) => set({ lineWidth: v }) },
        colorField('Glass House colour', r.glassColor, (v) => set({ glassColor: v })),
        { kind: 'number', label: 'Glass House opacity', value: pct(r.glassOpacity), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ glassOpacity: v / 100 }) },
        colorField('Clay colour', r.clayColor, (v) => set({ clayColor: v })),
        { kind: 'number', label: 'Watercolor edges', value: pct(r.watercolorEdges), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorEdges: v / 100 }) },
        { kind: 'number', label: 'Watercolor paper grain', value: pct(r.watercolorGrain), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorGrain: v / 100 }) },
        { kind: 'number', label: 'Watercolor bleed', value: pct(r.watercolorBleed), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorBleed: v / 100 }) },
      ],
    },
    {
      title: 'Camera and Sky',
      fields: [
        { kind: 'number', label: 'Exposure', value: r.exposure, min: 0.05, max: 8, step: 0.05, set: (v) => set({ exposure: v }) },
        {
          kind: 'select',
          label: 'Tone mapping',
          value: r.toneMapping,
          options: [
            { value: 'aces', label: 'ACES Filmic (saturated, exteriors)' },
            { value: 'agx', label: 'AgX (softer highlights)' },
            { value: 'neutral', label: 'Neutral (true colours, interiors)' },
          ],
          set: (v) => set({ toneMapping: v as 'aces' | 'agx' | 'neutral' }),
        },
        { kind: 'checkbox', label: 'Generated sky (else a plain backdrop)', value: r.sky, set: (v) => set({ sky: v }) },
        { kind: 'number', label: 'Cloud cover', value: pct(r.clouds), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ clouds: v / 100 }) },
        { kind: 'checkbox', label: 'Turn interior lights on after sunset', value: r.nightLights, set: (v) => set({ nightLights: v }) },
      ],
    },
    {
      title: 'Effects',
      fields: [
        { kind: 'checkbox', label: 'Ambient occlusion', value: r.ao, set: (v) => set({ ao: v }) },
        { kind: 'number', label: 'Occlusion amount', value: pct(r.aoIntensity), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ aoIntensity: v / 100 }) },
        { kind: 'checkbox', label: 'Bloom (glow around bright lights)', value: r.bloom, set: (v) => set({ bloom: v }) },
        { kind: 'number', label: 'Bloom strength', value: pct(r.bloomStrength), min: 0, max: 300, step: 5, unit: '%', set: (v) => set({ bloomStrength: v / 100 }) },
      ],
    },
    {
      title: 'Ray Tracing (Physically Based)',
      fields: [
        { kind: 'number', label: 'Light bounces', value: r.ptBounces, min: 1, max: 20, step: 1, set: (v) => set({ ptBounces: Math.round(v) }) },
        { kind: 'number', label: 'Maximum samples', value: r.ptMaxSamples, min: 1, max: 100000, step: 50, set: (v) => set({ ptMaxSamples: Math.round(v) }) },
        { kind: 'number', label: 'Sky light intensity', value: pct(r.ptEnvironment), min: 0, max: 1000, step: 10, unit: '%', set: (v) => set({ ptEnvironment: v / 100 }) },
        { kind: 'checkbox', label: 'Denoise', value: r.ptDenoise, set: (v) => set({ ptDenoise: v }) },
      ],
    },
  ];
  await app.ui.dialog({
    title: 'Rendering Options',
    width: '460px',
    body: (b) => {
      const p = el('p', 'muted', 'Changes apply to the 3D view right away and are saved with the plan.');
      b.append(p);
    },
    sections,
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

// ---------------------------------------------------------------------------
// Progress overlay

export interface Progress {
  set(fraction: number, text?: string): void;
  readonly cancelled: boolean;
  close(): void;
}

export function showProgress(title: string, cancellable = true): Progress {
  const backdrop = el('div', 'modal-backdrop');
  const box = el('div', 'modal rnd-progress-dialog');
  box.style.width = '360px';
  const h = el('h2', '', title);
  const body = el('div', 'modal-body');
  const text = el('div', 'muted', 'Starting…');
  const bar = el('div', 'rnd-progress');
  const fill = el('div');
  fill.style.width = '0%';
  bar.append(fill);
  body.append(text, bar);
  const buttons = el('div', 'modal-buttons');
  let cancelled = false;
  if (cancellable) {
    const c = el('button', '', 'Cancel');
    c.type = 'button';
    c.addEventListener('click', () => {
      cancelled = true;
      text.textContent = 'Cancelling…';
    });
    buttons.append(c);
  }
  box.append(h, body, buttons);
  backdrop.append(box);
  document.body.append(backdrop);
  return {
    set(f, t) {
      fill.style.width = `${Math.round(Math.max(0, Math.min(1, f)) * 100)}%`;
      if (t) text.textContent = t;
    },
    get cancelled() {
      return cancelled;
    },
    close() {
      backdrop.remove();
    },
  };
}

// ---------------------------------------------------------------------------
// Save Image

const PNG = [{ name: 'PNG image', extensions: ['png'] }];

export async function openSaveImage(app: App, rc: RenderingController): Promise<void> {
  const v = app.view3d;
  if (app.layout === 'plan' || app.layout === 'walk') {
    // Make sure the 3D pane has a size (captures use its camera and aspect).
    if (app.layout === 'plan') app.setLayout('split');
  }
  const buf = v.renderer.getDrawingBufferSize(new THREE.Vector2());
  const host = v.renderer.domElement.parentElement;
  const vw = Math.max(1, host?.clientWidth ?? buf.x);
  const vh = Math.max(1, host?.clientHeight ?? buf.y);
  const traced = rc.pt.active;
  const r = renderOf(app.store.data);
  const sizes = [
    { id: 'view', label: `View size (${vw} × ${vh})`, w: vw, h: vh },
    { id: 'view2', label: `2× view size (${vw * 2} × ${vh * 2})`, w: vw * 2, h: vh * 2 },
    { id: 'hd', label: 'HD (1920 × 1080)', w: 1920, h: 1080 },
    { id: 'qhd', label: 'QHD (2560 × 1440)', w: 2560, h: 1440 },
    { id: '4k', label: '4K UHD (3840 × 2160)', w: 3840, h: 2160 },
    { id: 'custom', label: 'Custom…', w: 1600, h: 1200 },
  ];
  const form = { size: 'view', w: 1600, h: 1200, samples: traced ? Math.max(r.ptMaxSamples, 64) : 0, current: traced };
  const info = traced ? rc.pt.info() : null;
  const res = await app.ui.dialog({
    title: 'Save Image',
    width: '420px',
    body: (b) => {
      const p = el(
        'p',
        'muted',
        traced
          ? 'Saves the ray traced view as a PNG. Larger sizes are traced again off-screen with the samples below.'
          : 'Saves the 3D view as a PNG with the current rendering technique, sun and effects.',
      );
      b.append(p);
    },
    sections: [
      {
        title: 'Image',
        fields: [
          {
            kind: 'select',
            label: 'Size',
            value: form.size,
            options: sizes.map((s) => ({ value: s.id, label: s.label })),
            set: (val) => (form.size = val),
          },
          { kind: 'number', label: 'Custom width', value: form.w, min: 16, max: 8192, step: 1, unit: 'px', set: (val) => (form.w = Math.round(val)) },
          { kind: 'number', label: 'Custom height', value: form.h, min: 16, max: 8192, step: 1, unit: 'px', set: (val) => (form.h = Math.round(val)) },
          ...(traced
            ? ([
                {
                  kind: 'checkbox',
                  label: `View size: use the current image (${info?.samples ?? 0} samples)`,
                  value: form.current,
                  set: (val: boolean) => (form.current = val),
                },
                { kind: 'number', label: 'Samples', value: form.samples, min: 1, max: 100000, step: 50, set: (val: number) => (form.samples = Math.round(val)) },
              ] as Field[])
            : []),
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Save…', primary: true },
    ],
  });
  if (res !== 'ok') return;
  const choice = sizes.find((s) => s.id === form.size) ?? sizes[0];
  const w = choice.id === 'custom' ? form.w : choice.w;
  const h = choice.id === 'custom' ? form.h : choice.h;
  let blob: Blob | null = null;
  if (traced) {
    if (choice.id === 'view' && form.current) {
      blob = await rc.pt.captureCurrent();
    } else {
      const prog = showProgress('Ray tracing image');
      try {
        blob = await rc.pt.renderImage(
          w,
          h,
          form.samples,
          (f) => prog.set(f, `${w} × ${h} — ${Math.floor(f * form.samples)} / ${form.samples} samples`),
          () => prog.cancelled,
        );
      } finally {
        prog.close();
      }
    }
  } else {
    blob = await rc.capture(w, h);
  }
  if (!blob) return;
  const saved = await app.files.save(`${planName(app)} - 3D.png`, blob, PNG);
  if (saved) app.ui.toast('Image saved', 'success');
}

// ---------------------------------------------------------------------------
// Shadow study images (one sheet with a frame per hour)

export async function openShadowImages(app: App, rc: RenderingController): Promise<void> {
  if (rc.pt.active) {
    app.ui.toast('Leave ray tracing first: shadow study images use the standard renderer.');
    return;
  }
  const sun = sunOf(app.store.data);
  const form = { date: sun.date, width: 640, labels: true };
  const res = await app.ui.dialog({
    title: 'Save Shadow Study Images',
    width: '420px',
    body: (b) => {
      b.append(el('p', 'muted', 'Renders the current 3D view once for every hour between sunrise and sunset and saves them on one PNG sheet, labelled with the time.'));
      const row = el('div', 'rnd-dialog');
      const grid = el('div', 'rnd-grid');
      const date = el('input');
      date.type = 'date';
      date.value = form.date;
      stopKeys(date);
      date.addEventListener('change', () => {
        if (parseDate(date.value)) form.date = date.value;
      });
      grid.append(el('label', '', 'Date'), date);
      row.append(grid);
      b.append(row);
    },
    sections: [
      {
        title: 'Frames',
        fields: [
          { kind: 'number', label: 'Frame width', value: form.width, min: 160, max: 1920, step: 10, unit: 'px', set: (v) => (form.width = Math.round(v)) },
          { kind: 'checkbox', label: 'Label each frame with the time', value: form.labels, set: (v) => (form.labels = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Render…', primary: true },
    ],
  });
  if (res !== 'ok') return;
  if (app.layout === 'plan') app.setLayout('split');
  const s = app.store.data.settings;
  const loc = { latitude: s.latitude, longitude: s.longitude };
  const hours = hourlyTimes({ ...sun, date: form.date }, loc);
  if (!hours.length) {
    app.ui.toast('The sun does not rise on that date at this location.');
    return;
  }
  const host = app.view3d.renderer.domElement.parentElement;
  const aspect = host && host.clientHeight > 0 ? host.clientWidth / host.clientHeight : 16 / 9;
  const fw = form.width;
  const fh = Math.round(fw / aspect);
  const cols = Math.min(4, Math.ceil(Math.sqrt(hours.length)));
  const rows = Math.ceil(hours.length / cols);
  const pad = 12;
  const head = 44;
  const sheet = document.createElement('canvas');
  sheet.width = cols * fw + (cols + 1) * pad;
  sheet.height = head + rows * fh + (rows + 1) * pad;
  const g = sheet.getContext('2d')!;
  g.fillStyle = '#ffffff';
  g.fillRect(0, 0, sheet.width, sheet.height);
  g.fillStyle = '#2a2925';
  g.font = '600 18px "Segoe UI", system-ui, sans-serif';
  g.textBaseline = 'middle';
  const place = s.sun?.city ?? `${loc.latitude.toFixed(2)}°, ${loc.longitude.toFixed(2)}°`;
  g.fillText(`Shadow study — ${formatDateLabel(form.date, true)} — ${place}`, pad, head / 2 + 4);
  const prog = showProgress('Rendering shadow study');
  try {
    for (let i = 0; i < hours.length; i++) {
      if (prog.cancelled) return;
      prog.set(i / hours.length, `${formatClock(hours[i], h24(app))} (${i + 1} of ${hours.length})`);
      rc.sun.setOverride({ date: form.date, minutes: hours[i] });
      rc.sun.tick();
      const blob = await rc.capture(fw, fh);
      if (!blob) continue;
      const bmp = await createImageBitmap(blob);
      const x = pad + (i % cols) * (fw + pad);
      const y = head + pad + Math.floor(i / cols) * (fh + pad);
      g.drawImage(bmp, x, y, fw, fh);
      bmp.close();
      g.strokeStyle = '#d6d3ca';
      g.lineWidth = 1;
      g.strokeRect(x + 0.5, y + 0.5, fw - 1, fh - 1);
      if (form.labels) {
        const label = formatClock(hours[i], h24(app));
        g.font = '600 14px "Segoe UI", system-ui, sans-serif';
        const tw = g.measureText(label).width + 16;
        g.fillStyle = 'rgba(22,26,34,0.75)';
        g.fillRect(x + 8, y + 8, tw, 24);
        g.fillStyle = '#ffffff';
        g.fillText(label, x + 16, y + 20);
      }
      await new Promise((r) => setTimeout(r, 0));
    }
  } finally {
    rc.sun.setOverride(null);
    prog.close();
  }
  const blob = await new Promise<Blob | null>((r) => sheet.toBlob((b) => r(b), 'image/png'));
  if (!blob) return;
  const saved = await app.files.save(`${planName(app)} - shadow study ${form.date}.png`, blob, PNG);
  if (saved) app.ui.toast('Shadow study saved', 'success');
}
