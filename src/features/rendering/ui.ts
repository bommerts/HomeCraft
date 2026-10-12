// On-screen controls inside the 3D pane: the optional rendering strip (time
// of day, technique, backdrop, sun study, export picture), the Render Status
// of Physically Based views in the status bar, the sun study panel with its
// clock, and the Cross Section Slider panel.

import type { App } from '../../core/app';
import { formatLength, parseLength } from '../../core/units';
import type { RenderingController } from './controller';
import { openAdjustSunlight, openExportPicture, openRenderOptions } from './dialogs';
import { TECHNIQUES, commitSun, sunOf, type RenderSettings, type TechniqueId } from './settings';
import { SLICE_LABELS, axisRange, nearSide, sliceLabel, type SliceAxis } from './slider';
import { compassName, formatClock, formatDateLabel, monthName, parseDate } from './solar';
import { DAY_SPEEDS, StudyPlayer, YEAR_SPEEDS, type StudyMode } from './study';

const ICONS = {
  sun: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><circle cx="8" cy="8" r="3" fill="currentColor" fill-opacity=".25"/><path d="M8 1.2v1.6M8 13.2v1.6M1.2 8h1.6M13.2 8h1.6M3.2 3.2l1.1 1.1M11.7 11.7l1.1 1.1M3.2 12.8l1.1-1.1M11.7 4.3l1.1-1.1"/></svg>',
  moon: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M13.3 10.2A5.6 5.6 0 0 1 5.8 2.7a5.6 5.6 0 1 0 7.5 7.5z" fill="currentColor" fill-opacity=".2"/></svg>',
  sky: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M4.5 12.5h7.2a2.8 2.8 0 0 0 .3-5.6 4 4 0 0 0-7.7.9 2.4 2.4 0 0 0 .2 4.7z"/></svg>',
  study: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M1.5 12.5h13"/><path d="M3 12.5a5 5 0 0 1 10 0"/><circle cx="8" cy="5.5" r="1.4" fill="currentColor"/><path d="M8 1.6v.9M4.6 3l.6.6M11.4 3l-.6.6"/></svg>',
  camera: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M2 5h2.5L6 3.2h4L11.5 5H14v7.8H2z"/><circle cx="8" cy="8.8" r="2.4"/></svg>',
  options: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M2 4h7M12 4h2M2 12h3M8 12h6M2 8h2M7 8h7"/><circle cx="10.5" cy="4" r="1.5"/><circle cx="6.5" cy="12" r="1.5"/><circle cx="5.5" cy="8" r="1.5"/></svg>',
};

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function iconButton(icon: string, title: string, label?: string, cls = ''): HTMLButtonElement {
  const b = el('button', `rnd-btn ${cls}`.trim());
  b.type = 'button';
  b.title = title;
  b.innerHTML = icon;
  if (label) b.append(el('span', '', label));
  return b;
}

/** Keys in our controls (arrows on a slider, letters in a select) must not drive the plan editor. */
function isolateKeys(root: HTMLElement): void {
  root.addEventListener('keydown', (e) => e.stopPropagation());
}

const h24 = (app: App): boolean => ['mm', 'cm', 'm'].includes(String(app.prefs.get('units')));

// ---------------------------------------------------------------------------

/** Preference: show the rendering strip (sun time, technique) inside 3D views. */
export const RENDER_BAR_PREF = 'renderingBar';

export class RenderingUi {
  private host: HTMLElement;
  private toolbar = el('div', 'rnd-toolbar');
  private sunBtn: HTMLButtonElement;
  private timeSlider = el('input');
  private timeLabel = el('span', 'rnd-time-label');
  private dateLabel = el('span', 'rnd-date-label');
  private techSelect = el('select', 'rnd-select');
  private skyBtn: HTMLButtonElement;
  private studyBtn: HTMLButtonElement;
  private dragging = false;
  private study: StudyPanel | null = null;
  private slider: SliderPanel | null = null;
  private lastStatus = '';

  constructor(
    private app: App,
    private rc: RenderingController,
  ) {
    this.host = app.view3d.renderer.domElement.parentElement ?? document.body;
    const tb = this.toolbar;
    isolateKeys(tb);
    tb.addEventListener('pointerdown', (e) => e.stopPropagation());

    this.sunBtn = iconButton(ICONS.sun, 'Adjust Sunlight…', undefined, 'rnd-sun-btn');
    this.sunBtn.addEventListener('click', () => void openAdjustSunlight(app, rc));

    const time = el('div', 'rnd-time');
    const s = this.timeSlider;
    s.type = 'range';
    s.min = '0';
    s.max = '1439';
    s.step = '5';
    s.title = "Time of day (the plan's Generic Sun): drag to move the sun";
    // Dragging previews the sun live; letting go commits one undo step.
    const commit = (): void => {
      if (!this.dragging) return;
      this.dragging = false;
      const minutes = Number(s.value);
      rc.sun.preview(null);
      const cur = sunOf(app.store.data);
      if (cur.minutes !== minutes || !cur.auto) commitSun(app, (d) => (d.settings.sun = { ...sunOf(d), minutes, auto: true }));
      s.blur();
    };
    s.addEventListener('pointerdown', () => {
      this.dragging = true;
      window.addEventListener('pointerup', () => setTimeout(commit, 0), { once: true });
    });
    s.addEventListener('input', () => {
      this.dragging = true;
      rc.sun.preview({ sun: { minutes: Number(s.value), auto: true } });
      this.timeLabel.textContent = formatClock(Number(s.value), h24(app));
    });
    s.addEventListener('change', commit);
    s.addEventListener('blur', commit);
    this.dateLabel.title = 'Adjust Sunlight…';
    this.dateLabel.addEventListener('click', () => void openAdjustSunlight(app, rc));
    time.append(s, this.timeLabel, this.dateLabel);

    this.studyBtn = iconButton(ICONS.study, 'Sun Study: animate the sun through the day or the year');
    this.studyBtn.addEventListener('click', () => this.toggleStudy());

    for (const t of TECHNIQUES) {
      const o = el('option', '', t.label);
      o.value = t.id;
      this.techSelect.append(o);
    }
    this.techSelect.title = 'Rendering Technique of this view';
    this.techSelect.addEventListener('change', () => {
      rc.setTechnique(this.techSelect.value as TechniqueId);
      this.techSelect.blur();
      this.refresh();
    });

    this.skyBtn = iconButton(ICONS.sky, 'Generated Sky (off: a plain backdrop color)');
    this.skyBtn.addEventListener('click', () => rc.set({ backdrop: rc.settings.backdrop === 'sky' ? 'color' : 'sky' }));

    const opts = iconButton(ICONS.options, 'Rendering Technique Options…');
    opts.addEventListener('click', () => openRenderOptions(app, rc));

    const save = iconButton(ICONS.camera, 'Export Picture…');
    save.addEventListener('click', () => void openExportPicture(app, rc));

    tb.append(this.sunBtn, time, this.studyBtn, el('span', 'rnd-sep'), this.techSelect, this.skyBtn, opts, el('span', 'rnd-sep'), save);
    this.host.append(tb);
    // Narrow 3D panes (split view) get a compact toolbar.
    new ResizeObserver(() => tb.classList.toggle('compact', this.host.clientWidth < 700)).observe(this.host);

    // Chief has no in-view toolbar in camera views: the strip is off by default (3D > Camera View Options).
    const showBar = (): void => void tb.classList.toggle('rnd-hidden', app.prefs.get(RENDER_BAR_PREF) !== true);
    showBar();
    app.prefs.onChange(showBar);
    rc.sun.onChange(() => this.refreshSun());
    rc.onChange(() => this.refresh());
    rc.pt.onInfo(() => this.refreshStatus());
    app.prefs.onChange(() => this.refreshSun());
    // A new or opened plan ends any sun study.
    app.store.onLoad(() => {
      this.study?.close();
      this.slider?.close();
    });
    app.views?.onChange(() => {
      this.slider?.sync();
      this.refreshStatus();
    });
    this.refresh();
    this.refreshSun();
  }

  private refreshSun(): void {
    const st = this.rc.sun.state;
    if (!st) return;
    const night = st.light.daylight < 0.12;
    this.sunBtn.innerHTML = night ? ICONS.moon : ICONS.sun;
    this.sunBtn.classList.toggle('night', night);
    this.timeSlider.disabled = this.rc.sun.overriding;
    if (!this.dragging) this.timeSlider.value = String(sunOf(this.app.store.data).minutes);
    this.timeLabel.textContent = st.source === 'time' ? formatClock(st.sun.minutes, h24(this.app)) : st.source === 'angle' ? 'Sun Angle' : st.source === 'off' ? 'Sunlight off' : 'Generic sun';
    const p = parseDate(st.sun.date);
    this.dateLabel.textContent = p ? `${monthName(p.m)} ${p.d}` : st.sun.date;
    this.sunBtn.title = `Adjust Sunlight… (altitude ${st.elevation.toFixed(0)}°, ${compassName(st.azimuth)})`;
  }

  refresh(): void {
    const r = this.rc.settings;
    this.techSelect.value = r.technique;
    for (const o of this.techSelect.options) o.disabled = o.value === 'pbr' && !this.rc.pbrAllowed();
    this.skyBtn.classList.toggle('on', r.backdrop === 'sky');
    this.studyBtn.classList.toggle('on', !!this.study);
    this.refreshStatus();
  }

  /** Render Status (status bar): the samples of a Physically Based view. */
  private refreshStatus(): void {
    const pt = this.rc.pt;
    let text = '';
    if (pt.active) {
      const i = pt.info();
      switch (i.status) {
        case 'loading':
        case 'preparing':
        case 'compiling':
          text = i.message || 'Rendering';
          break;
        case 'error':
          text = 'Ray tracing failed';
          break;
        case 'done':
          text = `Finished Rendering (${i.samples} samples)`;
          break;
        default:
          text = `Rendering: ${i.samples} / ${i.maxSamples} samples`;
      }
    }
    const ud = this.app.view3d.scene.userData as { renderStatus?: string };
    if (text) ud.renderStatus = text;
    else delete ud.renderStatus;
    if (text === this.lastStatus) return;
    this.lastStatus = text;
    // The status bar re-reads the scene's render status when it updates; show it now as well.
    const f = document.getElementById('status-render');
    const active = this.app.views?.active.kind;
    if (f && active && active !== 'plan' && active !== 'layout' && active !== 'materials-list') {
      f.textContent = text || 'Finished Rendering';
      f.hidden = false;
    }
  }

  // ---------------------------------------------------------------- sun study

  toggleStudy(force?: boolean): void {
    const open = force ?? !this.study;
    if (open && !this.study) {
      if (this.app.layout === 'plan') this.app.setLayout('split');
      this.study = new StudyPanel(this.app, this.rc, this.host, () => {
        this.study = null;
        this.refresh();
      });
    } else if (!open && this.study) {
      this.study.close();
    }
    this.refresh();
  }

  get studyOpen(): boolean {
    return !!this.study;
  }

  // ---------------------------------------------------------------- cross section slider

  toggleSlider(force?: boolean): void {
    const open = force ?? !this.slider;
    if (open && !this.slider) {
      if (this.app.layout === 'plan') this.app.setLayout('split');
      this.slider = new SliderPanel(this.app, this.rc, this.host, () => {
        this.slider = null;
      });
    } else if (!open && this.slider) this.slider.close();
  }

  get sliderOpen(): boolean {
    return !!this.slider;
  }
}

// ---------------------------------------------------------------------------

class StudyPanel {
  private panel = el('div', 'rnd-panel');
  private clock = el('div', 'rnd-clock');
  private clockTime = el('div', 'rnd-clock-time');
  private clockSub = el('div', 'rnd-clock-sub');
  private player: StudyPlayer;
  private scrub = el('input');
  private playBtn = el('button', 'primary', 'Play');
  private speed = el('select', 'rnd-select');
  private dateIn = el('input');
  private timeIn = el('input');
  private modeBtns: Record<StudyMode, HTMLButtonElement>;
  private dateRow = el('div', 'rnd-row');
  private timeRow = el('div', 'rnd-row');
  private hook: (dt: number) => void;
  private closed = false;

  constructor(
    private app: App,
    private rc: RenderingController,
    host: HTMLElement,
    private onClose: () => void,
  ) {
    const sun = sunOf(app.store.data);
    // A sun study animates the plan's date and time: show the Generic Sun from them while it runs.
    rc.sun.preview({ view: { sunSource: 'generic', sunMode: 'time', sunFollowsCamera: false, sunlight: true } });
    this.player = new StudyPlayer(
      { mode: 'day', date: sun.date, minutes: sun.minutes, speed: 60, loop: true },
      () => sunOf(this.app.store.data),
      () => ({ latitude: this.app.store.data.settings.latitude, longitude: this.app.store.data.settings.longitude }),
      (f) => this.rc.sun.setOverride(f),
      () => this.refresh(),
    );
    const p = this.panel;
    isolateKeys(p);
    p.addEventListener('pointerdown', (e) => e.stopPropagation());
    const head = el('div', 'rnd-panel-head');
    const close = el('button', '', '✕');
    close.type = 'button';
    close.title = 'Close the sun study';
    close.addEventListener('click', () => this.close());
    head.append(el('span', '', 'Sun Study'), close);

    const modeRow = el('div', 'rnd-row');
    const seg = el('div', 'rnd-seg');
    const mk = (mode: StudyMode, label: string): HTMLButtonElement => {
      const b = el('button', '', label);
      b.type = 'button';
      b.addEventListener('click', () => this.setMode(mode));
      seg.append(b);
      return b;
    };
    this.modeBtns = { day: mk('day', 'Sunrise to sunset'), year: mk('year', 'Year') };
    modeRow.append(el('span', 'rnd-row-label', 'Animate'), seg);

    this.dateIn.type = 'date';
    this.dateIn.value = sun.date;
    this.dateIn.addEventListener('change', () => {
      if (!parseDate(this.dateIn.value)) return;
      this.player.cfg.date = this.dateIn.value;
      this.player.reset();
    });
    this.dateRow.append(el('span', 'rnd-row-label', 'Date'), this.dateIn);
    this.timeIn.type = 'time';
    this.timeIn.step = '300';
    this.timeIn.value = toTimeValue(sun.minutes);
    this.timeIn.addEventListener('change', () => {
      const m = fromTimeValue(this.timeIn.value);
      if (m === null) return;
      this.player.cfg.minutes = m;
      this.player.reset(true);
    });
    this.timeRow.append(el('span', 'rnd-row-label', 'Time'), this.timeIn);

    const speedRow = el('div', 'rnd-row');
    this.speed.addEventListener('change', () => {
      this.player.cfg.speed = Number(this.speed.value);
      this.speed.blur();
    });
    const loopWrap = el('label', 'fld-check');
    const loop = el('input');
    loop.type = 'checkbox';
    loop.checked = true;
    loop.addEventListener('change', () => (this.player.cfg.loop = loop.checked));
    loopWrap.append(loop, el('span', '', 'Loop'));
    speedRow.append(el('span', 'rnd-row-label', 'Speed'), this.speed, loopWrap);

    const scrubRow = el('div', 'rnd-row');
    this.scrub.type = 'range';
    this.scrub.className = 'rnd-grow';
    this.scrub.step = 'any';
    this.scrub.addEventListener('input', () => {
      this.player.pause();
      this.player.seek(Number(this.scrub.value));
    });
    scrubRow.append(this.scrub);

    const actions = el('div', 'rnd-actions');
    this.playBtn.type = 'button';
    this.playBtn.addEventListener('click', () => (this.player.playing ? this.player.pause() : this.player.play()));
    const keep = el('button', '', 'Use This Time');
    keep.type = 'button';
    keep.title = "Set the plan's sun to the date and time shown";
    keep.addEventListener('click', () => {
      const f = this.player.frame();
      this.player.pause();
      commitSun(this.app, (d) => {
        d.settings.sun = { ...sunOf(d), date: f.date, minutes: Math.round(f.minutes), auto: true };
      });
      this.app.ui.toast(`Sun set to ${formatDateLabel(f.date)}, ${formatClock(f.minutes, h24(this.app))}`, 'success');
    });
    const images = el('button', '', 'Hourly Images…');
    images.type = 'button';
    images.title = 'Save a sheet of shadow images, one per hour';
    images.addEventListener('click', () => this.app.runCommand('rendering.sun.images'));
    actions.append(this.playBtn, keep, images);

    p.append(head, modeRow, this.dateRow, this.timeRow, speedRow, scrubRow, actions);
    this.clock.append(this.clockTime, this.clockSub);
    host.append(p, this.clock);

    this.hook = (dt) => this.player.tick(dt);
    app.view3d.frameHooks.push(this.hook);
    this.setMode('day');
    this.player.play();
  }

  private setMode(mode: StudyMode): void {
    const cfg = this.player.cfg;
    cfg.mode = mode;
    const speeds = mode === 'day' ? DAY_SPEEDS : YEAR_SPEEDS;
    this.speed.replaceChildren(
      ...speeds.map((s) => {
        const o = el('option', '', s.label);
        o.value = String(s.value);
        return o;
      }),
    );
    cfg.speed = mode === 'day' ? 60 : 30;
    this.speed.value = String(cfg.speed);
    this.dateRow.hidden = mode !== 'day';
    this.timeRow.hidden = mode !== 'year';
    this.player.reset();
  }

  private refresh(): void {
    const pl = this.player as StudyPlayer | undefined;
    // (The player reports its first frame while it is being constructed.)
    if (this.closed || !pl) return;
    const span = pl.span;
    this.scrub.min = String(span.start);
    this.scrub.max = String(span.end);
    if (document.activeElement !== this.scrub) this.scrub.value = String(pl.t);
    this.playBtn.textContent = pl.playing ? 'Pause' : 'Play';
    for (const [m, b] of Object.entries(this.modeBtns)) b.classList.toggle('on', m === pl.cfg.mode);
    const f = pl.frame();
    this.clockTime.textContent = pl.cfg.mode === 'day' ? formatClock(f.minutes, h24(this.app)) : formatDateLabel(f.date).replace(/, \d+$/, '');
    const st = this.rc.sun.state;
    const where = this.app.store.data.settings.sun?.city ?? '';
    const sub =
      pl.cfg.mode === 'day'
        ? `${formatDateLabel(f.date, true)}${where ? ` · ${where}` : ''}`
        : `${formatClock(f.minutes, h24(this.app))}${where ? ` · ${where}` : ''}`;
    const angles = st ? ` · Sun ${st.elevation.toFixed(0)}° ${compassName(st.azimuth)}` : '';
    this.clockSub.textContent = sub + (st && st.elevation > -1 ? angles : ' · Sun below the horizon');
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.player.stop();
    this.rc.sun.preview(null);
    const i = this.app.view3d.frameHooks.indexOf(this.hook);
    if (i >= 0) this.app.view3d.frameHooks.splice(i, 1);
    this.panel.remove();
    this.clock.remove();
    this.onClose();
  }
}

// ---------------------------------------------------------------------------
// Cross Section Slider [M p.1176]: a modeless panel; the view can still be
// navigated (and other views chosen) while it is open.

const AXES: { axis: SliceAxis; on: keyof RenderSettings; pos: keyof RenderSettings; from?: keyof RenderSettings }[] = [
  { axis: 'x', on: 'sliceX', pos: 'sliceXPos', from: 'sliceXFrom' },
  { axis: 'y', on: 'sliceY', pos: 'sliceYPos', from: 'sliceYFrom' },
  { axis: 'z', on: 'sliceZ', pos: 'sliceZPos' },
];

class SliderPanel {
  private panel = el('div', 'rnd-panel rnd-slider-panel');
  private rows: { check: HTMLInputElement; range: HTMLInputElement; text: HTMLInputElement; flip: HTMLButtonElement | null; name: HTMLSpanElement; axis: (typeof AXES)[number] }[] = [];
  private closed = false;
  private stop: () => void;

  constructor(
    private app: App,
    private rc: RenderingController,
    host: HTMLElement,
    private onClose: () => void,
  ) {
    const p = this.panel;
    isolateKeys(p);
    p.addEventListener('pointerdown', (e) => e.stopPropagation());
    const head = el('div', 'rnd-panel-head');
    head.append(el('span', '', 'Cross Section Slider'));
    p.append(head);
    for (const a of AXES) {
      const row = el('div', 'rnd-row rnd-slice-row');
      const lab = el('label', 'fld-check rnd-slice-label');
      const check = el('input');
      check.type = 'checkbox';
      const name = el('span', '', SLICE_LABELS[a.axis]);
      lab.append(check, name);
      const range = el('input', 'rnd-grow');
      range.type = 'range';
      range.min = '0';
      range.step = 'any';
      const text = el('input', 'fld-input rnd-slice-text');
      text.type = 'text';
      const flip = a.from ? el('button', 'rnd-flip', '⇄') : null;
      if (flip) {
        flip.type = 'button';
        flip.title = 'Cut from the other side';
      }
      check.addEventListener('change', () => this.rc.set({ [a.on]: check.checked, ...(check.checked ? this.startSide(a) : {}) } as Partial<RenderSettings>));
      range.addEventListener('input', () => this.rc.set({ [a.on]: true, [a.pos]: Number(range.value), ...this.startSide(a) } as Partial<RenderSettings>));
      text.addEventListener('change', () => {
        const v = parseLength(text.value);
        if (v === null || !Number.isFinite(v)) return;
        this.rc.set({ [a.on]: true, [a.pos]: Math.max(0, v), ...this.startSide(a) } as Partial<RenderSettings>);
      });
      flip?.addEventListener('click', () => {
        const cur = this.rc.settings[a.from!] as number;
        this.rc.set({ [a.from!]: -cur } as Partial<RenderSettings>);
      });
      const top = el('div', 'rnd-row');
      top.append(lab);
      if (flip) top.append(flip);
      row.append(range, text);
      p.append(top, row);
      this.rows.push({ check, range, text, flip, name, axis: a });
    }
    const actions = el('div', 'rnd-actions');
    const done = el('button', 'primary', 'Done');
    done.type = 'button';
    done.addEventListener('click', () => this.close());
    actions.append(done);
    p.append(actions, el('div', 'rnd-note muted', 'Positions are measured from the edge of the model the plane cuts first. Saved cameras keep their settings.'));
    host.append(p);
    this.stop = rc.onChange(() => this.sync());
    this.sync();
  }

  sync(): void {
    if (this.closed) return;
    const r = this.rc.settings;
    const box = this.app.view3d.bounds;
    for (const row of this.rows) {
      const [lo, hi] = axisRange(box, row.axis.axis);
      const span = Math.max(1, hi - lo);
      const on = r[row.axis.on] as boolean;
      const pos = r[row.axis.pos] as number;
      row.check.checked = on;
      row.name.textContent = sliceLabel(row.axis.axis, row.axis.from ? (r[row.axis.from] as number) : 1);
      row.range.max = String(Math.ceil(span));
      if (document.activeElement !== row.range) row.range.value = String(Math.min(pos, span));
      if (document.activeElement !== row.text) row.text.value = formatLength(pos);
      row.range.disabled = false;
    }
  }

  /** A plane that is switched on starts cutting from the side facing the camera (it opens the model up). */
  private startSide(a: (typeof AXES)[number]): Partial<RenderSettings> {
    if (!a.from || this.rc.settings[a.on]) return {};
    const v = this.app.view3d;
    return { [a.from]: nearSide(a.axis, v.bounds, v.camera.position) } as Partial<RenderSettings>;
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.stop();
    this.panel.remove();
    this.onClose();
  }
}

function toTimeValue(minutes: number): string {
  const m = Math.round(minutes);
  return `${String(Math.floor(m / 60) % 24).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
}

function fromTimeValue(v: string): number | null {
  const m = /^(\d{1,2}):(\d{2})/.exec(v);
  if (!m) return null;
  return Math.min(1439, Number(m[1]) * 60 + Number(m[2]));
}
