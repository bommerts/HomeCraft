// Dialogs: Adjust Sunlight, the plan's Sun Date, Time and Location,
// Rendering Technique Options (one panel per technique, like Chief
// Architect), Backdrop and Depth of Field, Depth Cue, Export Picture, and
// shadow study image sheets, plus a small progress overlay for long renders.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Field } from '../../core/registry';
import { PaneledDialog, type PanelDef } from '../../core/ui/paneled';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { formatLength, parseLength } from '../../core/units';
import { backdropsOf, findBackdrop, importBackdrop, removeBackdrop, setBackdropSpherical } from './backdrop';
import { CITIES, cityAt, cityByName } from './cities';
import type { RenderingController } from './controller';
import { hableAvailable } from './exposure';
import {
  TECHNIQUES,
  commitSun,
  nowInZone,
  renderOf,
  setRenderDefaults,
  sunOf,
  today,
  type RenderSettings,
  type TechniqueId,
} from './settings';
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
import { angleLabel, createSunAngleAtOrigin, findSunAngle, sunAnglesOf } from './sunangle';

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

/** A length typed in the user's units (feet-inches, mm...). */
function lengthInput(value: number, onChange: (v: number) => void, min = 0): HTMLInputElement {
  const i = el('input', 'fld-input rnd-num');
  i.type = 'text';
  i.value = formatLength(value);
  stopKeys(i);
  i.addEventListener('change', () => {
    const v = parseLength(i.value);
    if (v === null || !Number.isFinite(v) || v < min) {
      i.classList.add('invalid');
      setTimeout(() => i.classList.remove('invalid'), 700);
      return;
    }
    onChange(v);
    i.value = formatLength(v);
  });
  return i;
}

function radio(name: string, label: string, checked: boolean, on: () => void): { wrap: HTMLLabelElement; input: HTMLInputElement } {
  const wrap = el('label', 'rnd-radio');
  const input = el('input');
  input.type = 'radio';
  input.name = name;
  input.checked = checked;
  input.addEventListener('change', () => input.checked && on());
  wrap.append(input, el('span', '', label));
  return { wrap, input };
}

function checkbox(label: string, checked: boolean, on: (v: boolean) => void): { wrap: HTMLLabelElement; input: HTMLInputElement } {
  const wrap = el('label', 'rnd-radio');
  const input = el('input');
  input.type = 'checkbox';
  input.checked = checked;
  input.addEventListener('change', () => on(input.checked));
  wrap.append(input, el('span', '', label));
  return { wrap, input };
}

function button(label: string, run: () => void, title?: string): HTMLButtonElement {
  const b = el('button', 'cdlg-btn rnd-small-btn', label);
  b.type = 'button';
  if (title) b.title = title;
  b.addEventListener('click', run);
  return b;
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

/** "<plan> - <view>" for pictures of the active 3D view (e.g. "House - Camera 1"). */
export function pictureName(app: App): string {
  let view = '3D';
  try {
    const a = app.views?.active;
    if (a && a.kind !== 'plan') view = (a.name ?? a.typeLabel ?? '3D').replace(/[\\/:*?"<>|]+/g, ' ').trim() || '3D';
  } catch {
    // keep "3D"
  }
  return `${planName(app)} - ${view}`;
}

/** The plan's current local date and time at its location (3D > Lighting > Set Sun to Current Date and Time). */
export function planNow(app: App): { date: string; minutes: number } {
  const s = app.store.data.settings;
  const sun = sunOf(app.store.data);
  return nowInZone(sun.utcOffset, sun.dst, (date) => isDstInEffect(date, s.latitude, s.longitude));
}

// ---------------------------------------------------------------------------
// Sun Date, Time and Location (the plan's Generic Sun time and location)

interface SunDraft {
  latitude: number;
  longitude: number;
  northAngle: number;
  sun: SunSettings;
}

export async function openSunDateTime(app: App, rc: RenderingController): Promise<void> {
  const s = app.store.data.settings;
  const draft: SunDraft = { latitude: s.latitude, longitude: s.longitude, northAngle: s.northAngle, sun: { ...sunOf(app.store.data), auto: true } };
  let refresh = (): void => {};
  const update = (): void => {
    rc.sun.preview({ latitude: draft.latitude, longitude: draft.longitude, northAngle: draft.northAngle, sun: draft.sun });
    refresh();
  };
  const result = await app.ui.dialog({
    title: 'Sun Date, Time and Location',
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
      const dst = checkbox('Observe daylight saving time', draft.sun.dst, (v) => {
        draft.sun.dst = v;
        update();
      });
      const dstNote = el('span', 'muted');
      dst.wrap.append(dstNote);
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
      row('', dst.wrap);
      row('North', north, el('span', 'muted', '° clockwise from plan up'));

      // ------------------------------------------------ date and time
      const dt = el('fieldset');
      dt.append(el('legend', '', 'Date and Time'));
      const tg = el('div', 'rnd-grid');
      dt.append(tg);
      const trow = (label: string, ...w: HTMLElement[]): void => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        tg.append(l, box);
      };
      const date = el('input', 'fld-input');
      date.type = 'date';
      stopKeys(date);
      date.addEventListener('change', () => {
        if (!parseDate(date.value)) return;
        draft.sun.date = date.value;
        update();
      });
      const quickDates = el('div', 'rnd-quick');
      quickDates.append(
        button('Today', () => {
          draft.sun.date = today();
          update();
        }),
      );
      for (const q of SEASONS) {
        const b = button(q.label, () => {
          const y = parseDate(draft.sun.date)?.y ?? new Date().getFullYear();
          draft.sun.date = formatDate({ y, m: q.m, d: q.d });
          update();
        }, q.title);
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
        quickTimes.append(
          button(label, () => {
            const m = fn();
            if (m === null) return;
            draft.sun.minutes = Math.round(Math.max(0, Math.min(1439, m)));
            update();
          }),
        );
      };
      const times = (): ReturnType<typeof clockSunTimes> => clockSunTimes(draft.sun, draft);
      qt('Sunrise', () => times().sunrise);
      qt('9 AM', () => 9 * 60);
      qt('Solar noon', () => times().noon);
      qt('3 PM', () => 15 * 60);
      qt('Sunset', () => times().sunset);
      qt('Now', () => {
        const n = nowInZone(draft.sun.utcOffset, draft.sun.dst, (d) => isDstInEffect(d, draft.latitude, draft.longitude));
        draft.sun.date = n.date;
        return n.minutes;
      });
      trow('Date', date, quickDates);
      trow('Time', slider, timeLabel);
      trow('', quickTimes);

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
        dst.input.checked = draft.sun.dst;
        dstNote.textContent = draft.sun.dst ? (isDstInEffect(draft.sun.date, draft.latitude, draft.longitude) ? ' — in effect on this date' : ' — not in effect on this date') : '';
        north.value = String(Math.round(draft.northAngle * 100) / 100);
        date.value = draft.sun.date;
        slider.value = String(draft.sun.minutes);
        timeLabel.textContent = formatClock(draft.sun.minutes, h24(app));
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
// Adjust Sunlight (per view)

const SUN_KEYS: (keyof RenderSettings)[] = ['sunSource', 'sunAngleId', 'sunIntensity', 'sunColor', 'sunFollowsCamera', 'sunMode', 'sunTilt', 'sunDirection'];

export async function openAdjustSunlight(app: App, rc: RenderingController): Promise<void> {
  const r = rc.settings;
  const draft: Partial<RenderSettings> = {};
  for (const k of SUN_KEYS) (draft as Record<string, unknown>)[k] = r[k];
  // Without any Sun Angle the Generic Sun is used [M p.1223].
  if (draft.sunSource === 'angle' && !findSunAngle(app.store.data, draft.sunAngleId)) draft.sunSource = 'generic';
  let refresh = (): void => {};
  const update = (): void => {
    rc.sun.preview({ view: draft });
    refresh();
  };
  const stopWatch = app.store.onChange(() => refresh());
  const result = await app.ui.dialog({
    title: 'Adjust Sunlight',
    width: '500px',
    body: (body) => {
      const root = el('div', 'rnd-dialog');
      body.append(root);
      stopKeys(root);
      body.append(el('p', 'muted rnd-note', 'These settings apply to the active 3D view only. Other views keep their own sunlight.'));

      // ------------------------------------------------ Use Generic Sun
      const gen = el('fieldset');
      const genRadio = radio('rnd-sun-src', 'Use Generic Sun', draft.sunSource !== 'angle', () => {
        draft.sunSource = 'generic';
        update();
      });
      const genLegend = el('legend');
      genLegend.append(genRadio.wrap);
      gen.append(genLegend);
      const gg = el('div', 'rnd-grid');
      gen.append(gg);
      const grow = (label: string, ...w: HTMLElement[]): HTMLElement[] => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        gg.append(l, box);
        return [l, box];
      };
      const intensity = el('input');
      intensity.type = 'range';
      intensity.min = '0';
      intensity.max = '200';
      intensity.step = '1';
      const intensityNum = numberInput(100, 1, (v) => {
        draft.sunIntensity = v / 100;
        update();
      }, 0, 400);
      intensity.addEventListener('input', () => {
        draft.sunIntensity = Number(intensity.value) / 100;
        update();
      });
      grow('Intensity', intensity, intensityNum, el('span', 'muted', '%'));
      const color = el('input', 'rnd-color');
      color.type = 'color';
      color.addEventListener('input', () => {
        draft.sunColor = color.value;
        update();
      });
      grow('Color', color);
      const follow = checkbox('Sun Follows Camera', !!draft.sunFollowsCamera, (v) => {
        draft.sunFollowsCamera = v;
        update();
      });
      grow('', follow.wrap);
      const timeRadio = radio('rnd-sun-mode', "From the plan's date and time", draft.sunMode !== 'fixed', () => {
        draft.sunMode = 'time';
        update();
      });
      const timeText = el('span', 'muted');
      const timeBtn = button('Date, Time and Location…', () => void openSunDateTime(app, rc).then(() => update()));
      const fixedRadio = radio('rnd-sun-mode', 'Fixed angle', draft.sunMode === 'fixed', () => {
        draft.sunMode = 'fixed';
        update();
      });
      const posRows: HTMLElement[] = [];
      posRows.push(...grow('Position', timeRadio.wrap, timeText));
      posRows.push(...grow('', timeBtn));
      posRows.push(...grow('', fixedRadio.wrap));
      const tilt = numberInput(-45, 1, (v) => {
        draft.sunTilt = v;
        draft.sunMode = 'fixed';
        update();
      }, -90, 90);
      const dir = numberInput(45, 1, (v) => {
        draft.sunDirection = v;
        draft.sunMode = 'fixed';
        update();
      }, -360, 360);
      const fixedRows = [...grow('Tilt Angle', tilt, el('span', 'muted', '° (−90 points straight down)')), ...grow('Direction Angle', dir, el('span', 'muted', '° from screen right, counter-clockwise'))];
      const reset = button('Reset to Defaults', () => {
        const d = renderOf(app.store.data);
        for (const k of SUN_KEYS) if (k !== 'sunSource' && k !== 'sunAngleId') (draft as Record<string, unknown>)[k] = d[k];
        update();
      });
      grow('', reset);

      // ------------------------------------------------ Use Sun Angle
      const ang = el('fieldset');
      const angRadio = radio('rnd-sun-src', 'Use Sun Angle', draft.sunSource === 'angle', () => {
        draft.sunSource = 'angle';
        if (!findSunAngle(app.store.data, draft.sunAngleId)) draft.sunAngleId = sunAnglesOf(app.store.data)[0]?.id ?? '';
        update();
      });
      const angLegend = el('legend');
      angLegend.append(angRadio.wrap);
      ang.append(angLegend);
      const ag = el('div', 'rnd-inline rnd-wrap');
      ang.append(ag);
      const list = el('select', 'fld-input rnd-grow');
      list.addEventListener('change', () => {
        draft.sunAngleId = list.value;
        draft.sunSource = 'angle';
        update();
      });
      const newBtn = button('New…', () => {
        const id = createSunAngleAtOrigin(app);
        if (!id) return;
        draft.sunAngleId = id;
        draft.sunSource = 'angle';
        update();
        openSpecDialog(app, [{ type: 'sunangle', id }]);
      }, 'Create a Sun Angle at the plan origin on Floor 1');
      const editBtn = button('Edit…', () => {
        if (findSunAngle(app.store.data, list.value)) openSpecDialog(app, [{ type: 'sunangle', id: list.value }]);
      });
      const delBtn = button('Delete', () => {
        const id = list.value;
        if (!findSunAngle(app.store.data, id)) return;
        app.store.commit((d) => {
          d.sunAngles = sunAnglesOf(d).filter((s) => s.id !== id);
          if (d.sunShadows?.[id]) {
            const next = { ...d.sunShadows };
            delete next[id];
            d.sunShadows = next;
          }
        });
        draft.sunAngleId = sunAnglesOf(app.store.data)[0]?.id ?? '';
        if (!draft.sunAngleId) draft.sunSource = 'generic';
        update();
      });
      ag.append(list, newBtn, editBtn, delBtn);
      const angNote = el('p', 'muted rnd-note', '');
      ang.append(angNote);

      // ------------------------------------------------ readout
      const info = el('p', 'rnd-sun-readout');
      root.append(gen, ang, info);

      refresh = (): void => {
        const generic = draft.sunSource !== 'angle';
        genRadio.input.checked = generic;
        angRadio.input.checked = !generic;
        gen.classList.toggle('is-disabled', !generic);
        ang.classList.toggle('is-disabled', generic);
        const pct = Math.round((draft.sunIntensity ?? 1) * 100);
        intensity.value = String(Math.min(200, pct));
        intensityNum.value = String(pct);
        color.value = draft.sunColor ?? '#ffffff';
        follow.input.checked = !!draft.sunFollowsCamera;
        timeRadio.input.checked = draft.sunMode !== 'fixed';
        fixedRadio.input.checked = draft.sunMode === 'fixed';
        tilt.value = String(draft.sunTilt);
        dir.value = String(draft.sunDirection);
        const sun = sunOf(app.store.data);
        timeText.textContent = `${formatDateLabel(sun.date)}, ${formatClock(sun.minutes, h24(app))}`;
        const followOn = !!draft.sunFollowsCamera;
        for (const e of posRows) e.classList.toggle('is-disabled', followOn);
        for (const e of fixedRows) e.classList.toggle('is-disabled', followOn || draft.sunMode !== 'fixed');
        const angles = sunAnglesOf(app.store.data);
        list.replaceChildren(
          ...angles.map((s) => {
            const o = el('option', '', `${angleLabel(s, h24(app))}`);
            o.value = s.id;
            return o;
          }),
        );
        if (!angles.length) {
          const o = el('option', '', 'No Sun Angles in this plan');
          o.value = '';
          list.append(o);
        }
        list.value = draft.sunAngleId && angles.some((s) => s.id === draft.sunAngleId) ? draft.sunAngleId : angles[0]?.id ?? '';
        editBtn.disabled = delBtn.disabled = !angles.length;
        angNote.textContent = angles.length ? 'Sun Angles are placed with CAD > Sun Angle; each has its own date and time.' : 'Click New to create a Sun Angle, or place one with CAD > Sun Angle on Floor 1.';
        const st = rc.sun.state;
        if (st) {
          const src = st.source === 'angle' ? 'Sun Angle' : st.source === 'follow' ? 'follows the camera' : st.source === 'fixed' ? 'fixed angle' : st.source === 'off' ? 'sunlight off' : 'plan date and time';
          info.textContent = st.source === 'off' ? 'Sunlight is toggled off in this view (3D > Lighting > Toggle Sunlight).' : `Sun ${st.elevation.toFixed(1)}° above the horizon, ${compassName(st.azimuth)} (${src}).`;
        }
      };
      update();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  stopWatch();
  rc.sun.preview(null);
  if (result !== 'ok') return;
  rc.set(draft);
}

// ---------------------------------------------------------------------------
// Rendering Technique Options (one panel per technique)

const pct = (v: number): number => Math.round(v * 100);

/** Keys each technique panel owns (Reset to Defaults resets these). */
const PANEL_KEYS: Record<TechniqueId, (keyof RenderSettings)[]> = {
  standard: ['opaqueGlass', 'interiorAmbient', 'daytimeAmbient', 'nighttimeAmbient', 'handDrawnOnTop', 'exposure', 'toneMapping', 'ao', 'aoIntensity', 'bloom', 'bloomStrength'],
  lines: ['opaqueGlass', 'shadowIntensity', 'shadingContrast', 'lineWidth'],
  pbr: ['autoExposure', 'exposure', 'toneMapping', 'ptBounces', 'ptTransBounces', 'ptMaxSamples', 'ptDenoise', 'ptEnvironment', 'ptNightEnvironment', 'ptOnlyBackdrop', 'hue', 'saturation', 'brightness'],
  clay: ['clayColor', 'clayUseMaterial', 'opaqueGlass', 'aoIntensity', 'exposure', 'toneMapping', 'handDrawnOnTop'],
  glass: ['glassColor', 'glassOpacity', 'lineWidth'],
  technical: ['opaqueGlass', 'warmColor', 'coolColor', 'warmBlend', 'coolBlend', 'shadowIntensity', 'lineWidth'],
  watercolor: ['opaqueGlass', 'watercolorBleed', 'watercolorGrain', 'watercolorEdges', 'handDrawnOnTop'],
  handdrawn: ['opaqueGlass', 'hdColor', 'hdThickness', 'hdExtend', 'hdAmplitude', 'hdFrequency'],
  duotone: ['opaqueGlass', 'duoLight', 'duoDark', 'duoDesaturation', 'duoTone', 'handDrawnOnTop'],
};

function toneOptions(): { value: string; label: string }[] {
  return [
    ...(hableAvailable() ? [{ value: 'hable', label: 'Hable (interiors)' }] : []),
    { value: 'aces', label: 'ACES (exteriors)' },
    { value: 'agx', label: 'AgX (soft highlights)' },
    { value: 'neutral', label: 'Neutral (true colors)' },
  ];
}

function techniqueGroups(rc: RenderingController, id: TechniqueId, after: () => void): PanelDef['groups'] {
  const r = rc.settings;
  const set = (p: Partial<RenderSettings>): void => {
    rc.set(p);
    after();
  };
  const opaque: Field = { kind: 'checkbox', label: 'Opaque Window/Door Glass', value: r.opaqueGlass, set: (v) => set({ opaqueGlass: v }) };
  const hdOnTop: Field = { kind: 'checkbox', label: 'Hand Drawn Lines on Top', value: r.handDrawnOnTop, set: (v) => set({ handDrawnOnTop: v }) };
  const lineThickness: Field = { kind: 'number', label: 'Line Thickness', value: r.lineWidth, min: 0.5, max: 6, step: 0.25, unit: 'px', set: (v) => set({ lineWidth: v }) };
  const exposure: Field = { kind: 'number', label: 'Exposure', value: r.exposure, min: 0.05, max: 8, step: 0.05, set: (v) => set({ exposure: v, autoExposure: false }) };
  const tone: Field = { kind: 'select', label: 'Tone Mapping Operator', value: r.toneMapping, options: toneOptions(), set: (v) => set({ toneMapping: v as RenderSettings['toneMapping'] }) };
  switch (id) {
    case 'standard':
      return [
        { title: 'General', fields: [opaque] },
        {
          title: 'Ambient Light',
          fields: [
            { kind: 'number', label: 'Interior Ambient', value: pct(r.interiorAmbient), min: 0, max: 300, step: 5, unit: '%', set: (v) => set({ interiorAmbient: v / 100 }) },
            { kind: 'number', label: 'Daytime Ambient', value: pct(r.daytimeAmbient), min: 0, max: 300, step: 5, unit: '%', set: (v) => set({ daytimeAmbient: v / 100 }) },
            { kind: 'number', label: 'Nighttime Ambient', value: pct(r.nighttimeAmbient), min: 0, max: 300, step: 5, unit: '%', set: (v) => set({ nighttimeAmbient: v / 100 }) },
          ],
        },
        {
          title: 'Effects',
          fields: [
            exposure,
            tone,
            { kind: 'checkbox', label: 'Ambient Occlusion', value: r.ao, set: (v) => set({ ao: v }) },
            { kind: 'number', label: 'Occlusion Amount', value: pct(r.aoIntensity), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ aoIntensity: v / 100 }) },
            { kind: 'checkbox', label: 'Bloom', value: r.bloom, set: (v) => set({ bloom: v }) },
            { kind: 'number', label: 'Bloom Strength', value: pct(r.bloomStrength), min: 0, max: 300, step: 5, unit: '%', set: (v) => set({ bloomStrength: v / 100 }) },
          ],
        },
        { title: 'Hand Drawn Lines on Top', fields: [hdOnTop] },
      ];
    case 'lines':
      return [
        {
          title: 'General',
          fields: [
            opaque,
            { kind: 'number', label: 'Shadow Intensity', value: pct(r.shadowIntensity), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ shadowIntensity: v / 100 }) },
            { kind: 'checkbox', label: 'Apply Shading Contrast', value: r.shadingContrast, set: (v) => set({ shadingContrast: v }) },
            lineThickness,
          ],
        },
      ];
    case 'pbr':
      return [
        {
          title: 'Exposure',
          fields: [
            {
              kind: 'select',
              label: 'Exposure',
              value: r.autoExposure ? 'auto' : 'manual',
              options: [
                { value: 'auto', label: 'Automatic Exposure' },
                { value: 'manual', label: 'Manual Exposure' },
              ],
              set: (v) => set({ autoExposure: v === 'auto' }),
            },
            { ...exposure, label: 'Manual Exposure', set: (v: number) => set({ exposure: v, autoExposure: false }) } as Field,
            tone,
          ],
        },
        {
          title: 'Global Illumination',
          fields: [
            { kind: 'number', label: 'Opaque Bounces', value: r.ptBounces, min: 1, max: 20, step: 1, set: (v) => set({ ptBounces: Math.round(v) }) },
            { kind: 'number', label: 'Transmissive/Specular Bounces', value: r.ptTransBounces, min: 1, max: 30, step: 1, set: (v) => set({ ptTransBounces: Math.round(v) }) },
            { kind: 'number', label: 'Maximum Samples', value: r.ptMaxSamples, min: 1, max: 100000, step: 50, set: (v) => set({ ptMaxSamples: Math.round(v) }) },
            { kind: 'checkbox', label: 'Denoise', value: r.ptDenoise, set: (v) => set({ ptDenoise: v }) },
            { kind: 'number', label: 'Daytime Background Intensity', value: pct(r.ptEnvironment), min: 0, max: 1000, step: 10, unit: '%', set: (v) => set({ ptEnvironment: v / 100 }) },
            { kind: 'number', label: 'Nighttime Background Intensity', value: pct(r.ptNightEnvironment), min: 0, max: 1000, step: 10, unit: '%', set: (v) => set({ ptNightEnvironment: v / 100 }) },
            { kind: 'checkbox', label: 'Use Only Backdrop for Lighting', value: r.ptOnlyBackdrop, set: (v) => set({ ptOnlyBackdrop: v }) },
          ],
        },
        {
          title: 'Color Adjustment',
          fields: [
            { kind: 'number', label: 'Hue', value: r.hue, min: -180, max: 180, step: 5, unit: '°', set: (v) => set({ hue: v }) },
            { kind: 'number', label: 'Saturation', value: pct(r.saturation), min: 0, max: 200, step: 5, unit: '%', set: (v) => set({ saturation: v / 100 }) },
            { kind: 'number', label: 'Brightness', value: pct(r.brightness), min: 0, max: 200, step: 5, unit: '%', set: (v) => set({ brightness: v / 100 }) },
          ],
        },
      ];
    case 'clay':
      return [
        { title: 'General', fields: [opaque, exposure, tone] },
        {
          title: 'Color',
          fields: [
            {
              kind: 'select',
              label: 'Surface Color',
              value: r.clayUseMaterial ? 'material' : 'custom',
              options: [
                { value: 'material', label: 'Use Material Color' },
                { value: 'custom', label: 'Use Custom Color' },
              ],
              set: (v) => set({ clayUseMaterial: v === 'material' }),
            },
            { kind: 'color', label: 'Custom Color', value: r.clayColor, set: (v) => set({ clayColor: v, clayUseMaterial: false }) },
            { kind: 'number', label: 'Occlusion Amount', value: pct(r.aoIntensity), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ aoIntensity: v / 100 }) },
          ],
        },
        { title: 'Hand Drawn Lines on Top', fields: [hdOnTop] },
      ];
    case 'glass':
      return [
        {
          title: 'General',
          fields: [
            { kind: 'color', label: 'Color', value: r.glassColor, set: (v) => set({ glassColor: v }) },
            { kind: 'number', label: 'Transparency', value: 100 - pct(r.glassOpacity), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ glassOpacity: 1 - v / 100 }) },
            lineThickness,
          ],
        },
      ];
    case 'technical':
      return [
        { title: 'General', fields: [opaque] },
        {
          title: 'Effects',
          fields: [
            { kind: 'color', label: 'Warm Color', value: r.warmColor, set: (v) => set({ warmColor: v }) },
            { kind: 'number', label: 'Warm Blend', value: pct(r.warmBlend), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ warmBlend: v / 100 }) },
            { kind: 'color', label: 'Cool Color', value: r.coolColor, set: (v) => set({ coolColor: v }) },
            { kind: 'number', label: 'Cool Blend', value: pct(r.coolBlend), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ coolBlend: v / 100 }) },
            { kind: 'number', label: 'Shadow Intensity', value: pct(r.shadowIntensity), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ shadowIntensity: v / 100 }) },
          ],
        },
        { title: 'Surface Edge Line Style', fields: [lineThickness] },
      ];
    case 'watercolor':
      return [
        { title: 'General', fields: [opaque] },
        {
          title: 'Effects',
          fields: [
            { kind: 'number', label: 'Smooth Amount (color bleed)', value: pct(r.watercolorBleed), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorBleed: v / 100 }) },
            { kind: 'number', label: 'Pigment Settling (paper grain)', value: pct(r.watercolorGrain), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorGrain: v / 100 }) },
            { kind: 'number', label: 'Edge Strength', value: pct(r.watercolorEdges), min: 0, max: 200, step: 10, unit: '%', set: (v) => set({ watercolorEdges: v / 100 }) },
          ],
        },
        { title: 'Hand Drawn Lines on Top', fields: [hdOnTop] },
      ];
    case 'handdrawn':
      return [
        { title: 'General', fields: [opaque] },
        {
          title: 'Effects',
          fields: [
            { kind: 'color', label: 'Line Color', value: r.hdColor, set: (v) => set({ hdColor: v }) },
            { kind: 'number', label: 'Thickness', value: r.hdThickness, min: 0.5, max: 6, step: 0.25, unit: 'px', set: (v) => set({ hdThickness: v }) },
            { kind: 'length', label: 'Extend Amount', value: r.hdExtend, min: 0, max: 48, set: (v) => set({ hdExtend: v }) },
            { kind: 'length', label: 'Squiggle Amplitude', value: r.hdAmplitude, min: 0, max: 6, set: (v) => set({ hdAmplitude: v }) },
            { kind: 'number', label: 'Squiggle Frequency', value: r.hdFrequency, min: 0, max: 6, step: 0.25, set: (v) => set({ hdFrequency: v }) },
          ],
        },
      ];
    case 'duotone':
      return [
        { title: 'General', fields: [opaque] },
        {
          title: 'Color',
          fields: [
            { kind: 'color', label: 'Light Color', value: r.duoLight, set: (v) => set({ duoLight: v }) },
            { kind: 'color', label: 'Dark Color', value: r.duoDark, set: (v) => set({ duoDark: v }) },
            { kind: 'number', label: 'Desaturation', value: pct(r.duoDesaturation), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ duoDesaturation: v / 100 }) },
            { kind: 'number', label: 'Tone', value: pct(r.duoTone), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ duoTone: v / 100 }) },
          ],
        },
        { title: 'Hand Drawn Lines on Top', fields: [hdOnTop] },
      ];
  }
}

let optionsDialog: PaneledDialog | null = null;

export function openRenderOptions(app: App, rc: RenderingController): void {
  if (optionsDialog) return;
  const before = rc.views.snapshot();
  const label = (id: TechniqueId): string => TECHNIQUES.find((t) => t.id === id)?.label ?? id;
  const idOf = (name: string): TechniqueId | undefined => TECHNIQUES.find((t) => t.label === name)?.id;
  let dlg: PaneledDialog | null = null;
  const refresh = (): void => dlg?.refresh();
  const panels = (): PanelDef[] =>
    TECHNIQUES.map((t) => {
      const unavailable = t.id === 'pbr' && !rc.pbrAllowed();
      return {
        name: t.label,
        disabled: unavailable,
        groups: [
          ...(techniqueGroups(rc, t.id, refresh) ?? []),
          {
            title: 'Reset',
            fields: [
              {
                kind: 'button',
                label: 'Reset to Defaults',
                run: () => {
                  const d = renderOf(app.store.data);
                  const patch: Partial<RenderSettings> = {};
                  for (const k of PANEL_KEYS[t.id]) (patch as Record<string, unknown>)[k] = d[k];
                  rc.set(patch);
                  refresh();
                },
              },
              {
                kind: 'button',
                label: 'Use as Defaults for New Views',
                run: () => {
                  const cur = rc.settings;
                  const patch: Partial<RenderSettings> = {};
                  for (const k of PANEL_KEYS[t.id]) (patch as Record<string, unknown>)[k] = cur[k];
                  setRenderDefaults(app, patch);
                  app.ui.toast(`${t.label} options will be used by new 3D views.`, 'success');
                },
              },
            ],
          },
        ],
      };
    });
  // The dialog follows the view (technique switched from the menu, another tab...).
  const stop = rc.onChange(() => refresh());
  const close = (): void => {
    stop();
    dlg?.close();
    dlg = null;
    optionsDialog = null;
  };
  // In Chief the panel list chooses the view's technique.
  dlg = new PaneledDialog({
    title: 'Rendering Technique Options',
    key: 'rendering-technique-options',
    width: 640,
    height: 560,
    numberStyle: false,
    initialPanel: label(rc.technique),
    panels,
    onPanel: (name) => {
      const id = idOf(name);
      if (id && id !== rc.technique) rc.setTechnique(id);
    },
    onOk: close,
    onCancel: () => {
      rc.views.restore(before);
      rc.syncSettings();
      close();
    },
  });
  optionsDialog = dlg;
}

// ---------------------------------------------------------------------------
// Backdrop and Depth of Field (per view)

export async function openBackdrop(app: App, rc: RenderingController): Promise<void> {
  const before = rc.views.snapshot();
  let refresh = (): void => {};
  const stopWatch = app.store.onChange(() => refresh());
  const res = await app.ui.dialog({
    title: 'Backdrop',
    width: '480px',
    body: (body) => {
      const root = el('div', 'rnd-dialog');
      stopKeys(root);
      body.append(root);
      const bd = el('fieldset');
      bd.append(el('legend', '', 'Backdrop'));
      const grid = el('div', 'rnd-grid');
      bd.append(grid);
      const row = (label: string, ...w: HTMLElement[]): HTMLElement[] => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        grid.append(l, box);
        return [l, box];
      };
      const kind = el('select', 'fld-input');
      for (const [v, t] of [
        ['sky', 'Generated Sky'],
        ['color', 'Color'],
        ['image', 'Backdrop Image'],
      ]) {
        const o = el('option', '', t);
        o.value = v;
        kind.append(o);
      }
      kind.addEventListener('change', () => {
        rc.set({ backdrop: kind.value as RenderSettings['backdrop'] });
        refresh();
      });
      row('Use', kind);
      const color = el('input', 'rnd-color');
      color.type = 'color';
      color.addEventListener('input', () => rc.set({ backgroundColor: color.value }));
      const followTime = button('Follow Time of Day', () => {
        rc.set({ backgroundColor: '' });
        refresh();
      }, 'A plain color that changes with the sun (dusk, night)');
      const colorRows = row('Color', color, followTime);
      const clouds = numberInput(25, 5, (v) => rc.set({ clouds: v / 100 }), 0, 100);
      const skyRows = row('Cloud cover', clouds, el('span', 'muted', '%'));
      const image = el('select', 'fld-input rnd-grow');
      image.addEventListener('change', () => {
        rc.set({ backdropImage: image.value, backdrop: 'image' });
        refresh();
      });
      const imp = button('Import…', () =>
        void importBackdrop(app).then((id) => {
          if (id) rc.set({ backdropImage: id, backdrop: 'image' });
          refresh();
        }),
      );
      const del = button('Remove', () => {
        const id = image.value;
        if (!id) return;
        removeBackdrop(app, id);
        if (rc.settings.backdropImage === id) rc.set({ backdropImage: '', backdrop: 'sky' });
        refresh();
      });
      const imageRows = row('Image', image, imp, del);
      const sph = checkbox('Spherical (360° panorama; lights Physically Based views)', false, (v) => {
        const id = rc.settings.backdropImage;
        if (id) setBackdropSpherical(app, id, v);
        rc.set({ backdropSpherical: v });
        refresh();
      });
      const sphRows = row('', sph.wrap);
      const rot = numberInput(0, 5, (v) => rc.set({ backdropRotation: v }), -360, 360);
      const rotRows = row('Rotation', rot, el('span', 'muted', '°'));

      const dof = el('fieldset');
      dof.append(el('legend', '', 'Depth of Field'));
      const dg = el('div', 'rnd-grid');
      dof.append(dg);
      const drow = (label: string, ...w: HTMLElement[]): void => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        dg.append(l, box);
      };
      const dofOn = checkbox('Use Depth of Field', false, (v) => rc.set({ dof: v }));
      drow('', dofOn.wrap);
      const fstop = numberInput(4, 0.5, (v) => rc.set({ fStop: v }), 0.5, 64);
      drow('F-Stop', fstop);
      const focus = lengthInput(0, (v) => rc.set({ focusDistance: Math.min(100000, v) }));
      drow('Focus Distance', focus, el('span', 'muted', '0 = the camera’s focal point'));
      root.append(bd, dof);

      refresh = (): void => {
        const r = rc.settings;
        kind.value = r.backdrop;
        color.value = r.backgroundColor || '#c7dbed';
        clouds.value = String(pct(r.clouds));
        const list = backdropsOf(app);
        image.replaceChildren(
          ...list.map((b) => {
            const o = el('option', '', `${b.name}${b.spherical ? ' (360°)' : ''}`);
            o.value = b.id;
            return o;
          }),
        );
        if (!list.length) {
          const o = el('option', '', 'No imported backdrops');
          o.value = '';
          image.append(o);
        }
        image.value = list.some((b) => b.id === r.backdropImage) ? r.backdropImage : list[0]?.id ?? '';
        const asset = findBackdrop(app, image.value);
        sph.input.checked = !!asset?.spherical;
        rot.value = String(Math.round(r.backdropRotation));
        for (const e of colorRows) e.hidden = r.backdrop !== 'color';
        for (const e of skyRows) e.hidden = r.backdrop !== 'sky';
        for (const e of [...imageRows, ...sphRows]) e.hidden = r.backdrop !== 'image';
        for (const e of rotRows) e.hidden = r.backdrop !== 'image' || !asset?.spherical;
        del.disabled = !asset;
        dofOn.input.checked = r.dof;
        fstop.value = String(r.fStop);
        if (document.activeElement !== focus) focus.value = formatLength(r.focusDistance);
      };
      refresh();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  stopWatch();
  if (res !== 'ok') {
    rc.views.restore(before);
    rc.syncSettings();
  }
}

// ---------------------------------------------------------------------------
// Depth Cue (per view)

export async function openDepthCue(app: App, rc: RenderingController): Promise<void> {
  const before = rc.views.snapshot();
  const r = rc.settings;
  let sync = r.depthStart === r.depthEnd;
  const res = await app.ui.dialog({
    title: 'Depth Cue',
    width: '420px',
    body: (b) => b.append(el('p', 'muted', 'Fog over surfaces in the distance: nearer surfaces stand out. Distances are measured beyond the focal point (the cut line in cross sections and elevations).')),
    sections: [
      {
        title: 'Depth Cue',
        fields: [
          { kind: 'checkbox', label: 'Use Depth Cue', value: r.depthCue, set: (v) => rc.set({ depthCue: v }) },
          { kind: 'checkbox', label: 'Keep Start/End in Sync', value: sync, set: (v) => (sync = v) },
          { kind: 'length', label: 'Start', value: r.depthStart, min: 0, set: (v) => rc.set(sync ? { depthStart: v, depthEnd: v } : { depthStart: v, depthEnd: Math.max(v, rc.settings.depthEnd) }) },
          { kind: 'length', label: 'End', value: r.depthEnd, min: 0, set: (v) => rc.set(sync ? { depthStart: v, depthEnd: v } : { depthEnd: Math.max(v, rc.settings.depthStart) }) },
          { kind: 'number', label: 'Fog Opacity', value: pct(r.depthOpacity), min: 0, max: 100, step: 5, unit: '%', set: (v) => rc.set({ depthOpacity: v / 100 }) },
          { kind: 'color', label: 'Fog Color', value: r.depthColor, set: (v) => rc.set({ depthColor: v }) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (res !== 'ok') {
    rc.views.restore(before);
    rc.syncSettings();
  }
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
// Export Picture (3D views)

export const PICTURE_FORMATS = [
  { id: 'png', label: 'PNG (*.png)', mime: 'image/png', ext: 'png' },
  { id: 'jpg', label: 'JPEG (*.jpg)', mime: 'image/jpeg', ext: 'jpg' },
  { id: 'webp', label: 'WEBP (*.webp)', mime: 'image/webp', ext: 'webp' },
];

/** Pixel size of a picture given in inches at a resolution, keeping it within the limits. */
export function inchesToPixels(inches: number, dpi: number): number {
  return Math.max(16, Math.min(8192, Math.round(inches * dpi)));
}

export async function openExportPicture(app: App, rc: RenderingController): Promise<void> {
  const v = app.view3d;
  if (app.layout === 'plan') app.setLayout('split');
  const buf = v.renderer.getDrawingBufferSize(new THREE.Vector2());
  const host = v.renderer.domElement.parentElement;
  const vw = Math.max(1, host?.clientWidth ?? buf.x);
  const vh = Math.max(1, host?.clientHeight ?? buf.y);
  const traced = rc.pt.active;
  const r = rc.settings;
  const sizes = [
    { id: 'view', label: `Current view size (${vw} × ${vh})`, w: vw, h: vh },
    { id: 'view2', label: `2× view size (${vw * 2} × ${vh * 2})`, w: vw * 2, h: vh * 2 },
    { id: 'hd', label: 'HD (1920 × 1080)', w: 1920, h: 1080 },
    { id: 'qhd', label: 'QHD (2560 × 1440)', w: 2560, h: 1440 },
    { id: '4k', label: '4K UHD (3840 × 2160)', w: 3840, h: 2160 },
    { id: 'pixels', label: 'Custom (pixels)', w: vw, h: vh },
    { id: 'inches', label: 'Custom (inches at a resolution)', w: vw, h: vh },
  ];
  const form = {
    format: 'png',
    size: 'view',
    w: vw * 2,
    h: vh * 2,
    inW: 10,
    inH: Math.round((10 * vh * 100) / vw) / 100,
    dpi: 300,
    lock: true,
    quality: 92,
    samples: traced ? Math.max(r.ptMaxSamples, 64) : 0,
    current: traced,
  };
  const aspect = vw / vh;
  const info = traced ? rc.pt.info() : null;
  const res = await app.ui.dialog({
    title: 'Export Picture',
    width: '460px',
    body: (b) => {
      const root = el('div', 'rnd-dialog');
      stopKeys(root);
      b.append(root);
      const fs1 = el('fieldset');
      fs1.append(el('legend', '', 'Picture File Format'));
      const g1 = el('div', 'rnd-grid');
      fs1.append(g1);
      const fmt = el('select', 'fld-input');
      for (const f of PICTURE_FORMATS) {
        const o = el('option', '', f.label);
        o.value = f.id;
        fmt.append(o);
      }
      fmt.value = form.format;
      const quality = numberInput(form.quality, 1, (x) => (form.quality = x), 10, 100);
      const qBox = el('span', 'rnd-inline');
      qBox.append(el('span', 'muted', 'Quality'), quality, el('span', 'muted', '%'));
      g1.append(el('label', '', 'Format'), (() => {
        const box = el('div', 'rnd-inline');
        box.append(fmt, qBox);
        return box;
      })());

      const fs2 = el('fieldset');
      fs2.append(el('legend', '', 'Image Size'));
      const g2 = el('div', 'rnd-grid');
      fs2.append(g2);
      const row = (label: string, ...w: HTMLElement[]): HTMLElement[] => {
        const l = el('label', '', label);
        const box = el('div', 'rnd-inline');
        box.append(...w);
        g2.append(l, box);
        return [l, box];
      };
      const size = el('select', 'fld-input');
      for (const s of sizes) {
        const o = el('option', '', s.label);
        o.value = s.id;
        size.append(o);
      }
      size.value = form.size;
      row('Size', size);
      const pw = numberInput(form.w, 1, (x) => {
        form.w = Math.round(x);
        if (form.lock) form.h = Math.max(16, Math.round(form.w / aspect));
        refresh();
      }, 16, 8192);
      const ph = numberInput(form.h, 1, (x) => {
        form.h = Math.round(x);
        if (form.lock) form.w = Math.max(16, Math.round(form.h * aspect));
        refresh();
      }, 16, 8192);
      const pxRows = row('Width × Height', pw, el('span', 'muted', '×'), ph, el('span', 'muted', 'pixels'));
      const iw = numberInput(form.inW, 0.25, (x) => {
        form.inW = x;
        if (form.lock) form.inH = Math.round((x / aspect) * 100) / 100;
        refresh();
      }, 0.5, 200);
      const ih = numberInput(form.inH, 0.25, (x) => {
        form.inH = x;
        if (form.lock) form.inW = Math.round(x * aspect * 100) / 100;
        refresh();
      }, 0.5, 200);
      const inRows = row('Width × Height', iw, el('span', 'muted', '×'), ih, el('span', 'muted', 'inches'));
      const dpi = numberInput(form.dpi, 1, (x) => {
        form.dpi = Math.round(x);
        refresh();
      }, 36, 1200);
      const dpiNote = el('span', 'muted');
      const dpiRows = row('Resolution', dpi, el('span', 'muted', 'DPI'), dpiNote);
      const lock = checkbox('Lock Aspect Ratio', form.lock, (x) => (form.lock = x));
      const lockRows = row('', lock.wrap);

      const fs3 = el('fieldset');
      fs3.append(el('legend', '', 'Physically Based'));
      const g3 = el('div', 'rnd-grid');
      fs3.append(g3);
      const cur = checkbox(`Current view size: use the image so far (${info?.samples ?? 0} samples)`, form.current, (x) => {
        form.current = x;
        refresh();
      });
      const samples = numberInput(form.samples, 50, (x) => (form.samples = Math.round(x)), 1, 100000);
      g3.append(el('label', '', ''), cur.wrap, el('label', '', 'Samples'), samples);
      root.append(fs1, fs2);
      if (traced) root.append(fs3);
      root.append(el('p', 'muted rnd-note', traced ? 'Sizes other than the current view are traced again off-screen with the samples above, then denoised.' : 'The picture uses the view’s rendering technique, sunlight and effects.'));

      const refresh = (): void => {
        const s = form.size;
        for (const e of pxRows) e.hidden = s !== 'pixels';
        for (const e of [...inRows, ...dpiRows]) e.hidden = s !== 'inches';
        for (const e of lockRows) e.hidden = s !== 'pixels' && s !== 'inches';
        pw.value = String(form.w);
        ph.value = String(form.h);
        iw.value = String(form.inW);
        ih.value = String(form.inH);
        dpiNote.textContent = `= ${inchesToPixels(form.inW, form.dpi)} × ${inchesToPixels(form.inH, form.dpi)} pixels`;
        qBox.hidden = form.format === 'png';
        samples.disabled = form.current && s === 'view';
      };
      fmt.addEventListener('change', () => {
        form.format = fmt.value;
        refresh();
      });
      size.addEventListener('change', () => {
        form.size = size.value;
        refresh();
      });
      refresh();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Save…', primary: true },
    ],
  });
  if (res !== 'ok') return;
  const choice = sizes.find((s) => s.id === form.size) ?? sizes[0];
  let w = choice.w;
  let h = choice.h;
  if (choice.id === 'pixels') {
    w = form.w;
    h = form.h;
  } else if (choice.id === 'inches') {
    w = inchesToPixels(form.inW, form.dpi);
    h = inchesToPixels(form.inH, form.dpi);
  }
  const fmt = PICTURE_FORMATS.find((f) => f.id === form.format) ?? PICTURE_FORMATS[0];
  const quality = form.quality / 100;
  let blob: Blob | null = null;
  if (traced) {
    if (choice.id === 'view' && form.current) blob = await rc.pt.captureCurrent(fmt.mime, quality);
    else {
      const prog = showProgress('Ray tracing picture');
      try {
        blob = await rc.capture(w, h, {
          samples: form.samples,
          progress: (f) => prog.set(f, `${w} × ${h} — ${Math.floor(f * form.samples)} / ${form.samples} samples`),
          cancelled: () => prog.cancelled,
          type: fmt.mime,
          quality,
        });
      } finally {
        prog.close();
      }
    }
  } else {
    blob = await rc.capture(w, h, { type: fmt.mime, quality });
  }
  if (!blob) return;
  const saved = await app.files.save(`${pictureName(app)}.${fmt.ext}`, blob, [{ name: fmt.label.replace(/ \(.*$/, ''), extensions: [fmt.ext] }]);
  if (saved) app.ui.toast('Picture saved', 'success');
}

// ---------------------------------------------------------------------------
// Shadow study images (one sheet with a frame per hour)

const PNG = [{ name: 'PNG image', extensions: ['png'] }];

export async function openShadowImages(app: App, rc: RenderingController): Promise<void> {
  if (rc.pt.active) {
    app.ui.toast('Switch the view to another rendering technique first: shadow study images use the standard renderer.');
    return;
  }
  const sun = sunOf(app.store.data);
  const form = { date: sun.date, width: 640, labels: true };
  const res = await app.ui.dialog({
    title: 'Save Shadow Study Images',
    width: '420px',
    body: (b) => {
      b.append(el('p', 'muted', 'Renders the current 3D view once for every hour between sunrise and sunset and saves them on one PNG sheet, labeled with the time.'));
      const row = el('div', 'rnd-dialog');
      const grid = el('div', 'rnd-grid');
      const date = el('input', 'fld-input');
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
  // The study animates the plan's date and time: the view uses it for this render.
  const prevView = rc.settings;
  const useTime = prevView.sunSource !== 'generic' || prevView.sunMode !== 'time' || prevView.sunFollowsCamera || !prevView.sunlight;
  if (useTime) rc.sun.preview({ view: { sunSource: 'generic', sunMode: 'time', sunFollowsCamera: false, sunlight: true } });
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
    if (useTime) rc.sun.preview(null);
    prog.close();
  }
  const blob = await new Promise<Blob | null>((r) => sheet.toBlob((b) => r(b), 'image/png'));
  if (!blob) return;
  const saved = await app.files.save(`${planName(app)} - shadow study ${form.date}.png`, blob, PNG);
  if (saved) app.ui.toast('Shadow study saved', 'success');
}
