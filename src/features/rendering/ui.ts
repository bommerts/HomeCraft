// On-screen controls inside the 3D pane: the floating rendering toolbar
// (time of day, technique, sky, ray trace, save image), the ray tracing bar
// (samples, pause, save, exit) and the sun study panel with its clock.

import type { App } from '../../core/app';
import type { RenderingController } from './controller';
import { openRenderOptions, openSaveImage, openSunSettings } from './dialogs';
import { TECHNIQUES, commitSun, setRender, sunOf, type TechniqueId } from './settings';
import { compassName, formatClock, formatDateLabel, monthName, parseDate } from './solar';
import { DAY_SPEEDS, StudyPlayer, YEAR_SPEEDS, type StudyMode } from './study';

const ICONS = {
  sun: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><circle cx="8" cy="8" r="3" fill="currentColor" fill-opacity=".25"/><path d="M8 1.2v1.6M8 13.2v1.6M1.2 8h1.6M13.2 8h1.6M3.2 3.2l1.1 1.1M11.7 11.7l1.1 1.1M3.2 12.8l1.1-1.1M11.7 4.3l1.1-1.1"/></svg>',
  moon: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M13.3 10.2A5.6 5.6 0 0 1 5.8 2.7a5.6 5.6 0 1 0 7.5 7.5z" fill="currentColor" fill-opacity=".2"/></svg>',
  sky: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M4.5 12.5h7.2a2.8 2.8 0 0 0 .3-5.6 4 4 0 0 0-7.7.9 2.4 2.4 0 0 0 .2 4.7z"/></svg>',
  study: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M1.5 12.5h13"/><path d="M3 12.5a5 5 0 0 1 10 0"/><circle cx="8" cy="5.5" r="1.4" fill="currentColor"/><path d="M8 1.6v.9M4.6 3l.6.6M11.4 3l-.6.6"/></svg>',
  trace: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 13.5l5-6 3 3 4-6"/><circle cx="14" cy="4.5" r="1.1" fill="currentColor"/><circle cx="2" cy="13.5" r="1.1" fill="currentColor"/></svg>',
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

/** Preference: show the rendering strip (sun time, technique, ray trace) inside 3D views. */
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
  private traceBtn: HTMLButtonElement;
  private traceBar: HTMLElement | null = null;
  private dragging = false;
  private study: StudyPanel | null = null;

  constructor(
    private app: App,
    private rc: RenderingController,
  ) {
    this.host = app.view3d.renderer.domElement.parentElement ?? document.body;
    const tb = this.toolbar;
    isolateKeys(tb);
    tb.addEventListener('pointerdown', (e) => e.stopPropagation());

    this.sunBtn = iconButton(ICONS.sun, 'Sun Settings…', undefined, 'rnd-sun-btn');
    this.sunBtn.addEventListener('click', () => void openSunSettings(app, rc));

    const time = el('div', 'rnd-time');
    const s = this.timeSlider;
    s.type = 'range';
    s.min = '0';
    s.max = '1439';
    s.step = '5';
    s.title = 'Time of day (drag to move the sun)';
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
    this.dateLabel.title = 'Sun Settings…';
    this.dateLabel.addEventListener('click', () => void openSunSettings(app, rc));
    time.append(s, this.timeLabel, this.dateLabel);

    this.studyBtn = iconButton(ICONS.study, 'Sun Study: animate the sun through the day or the year');
    this.studyBtn.addEventListener('click', () => this.toggleStudy());

    for (const t of TECHNIQUES) {
      const o = el('option', '', t.label);
      o.value = t.id;
      this.techSelect.append(o);
    }
    this.techSelect.title = 'Rendering technique';
    this.techSelect.addEventListener('change', () => {
      rc.setTechnique(this.techSelect.value as TechniqueId);
      this.techSelect.blur();
    });

    this.skyBtn = iconButton(ICONS.sky, 'Generated sky (off: plain backdrop)');
    this.skyBtn.addEventListener('click', () => setRender(app, { sky: !rc.settings.sky }));

    const opts = iconButton(ICONS.options, 'Rendering Options…');
    opts.addEventListener('click', () => void openRenderOptions(app, rc));

    this.traceBtn = iconButton(ICONS.trace, 'Ray trace the view (Physically Based rendering)', 'Ray Trace', 'rnd-trace');
    this.traceBtn.addEventListener('click', () => rc.toggleRayTrace());

    const save = iconButton(ICONS.camera, 'Save Image…');
    save.addEventListener('click', () => void openSaveImage(app, rc));

    tb.append(this.sunBtn, time, this.studyBtn, el('span', 'rnd-sep'), this.techSelect, this.skyBtn, opts, el('span', 'rnd-sep'), this.traceBtn, save);
    this.host.append(tb);
    // Narrow 3D panes (split view) get a compact toolbar.
    new ResizeObserver(() => tb.classList.toggle('compact', this.host.clientWidth < 700)).observe(this.host);

    // Chief has no in-view toolbar in camera views: the strip is off by default (3D > Camera View Options).
    const showBar = (): void => void tb.classList.toggle('rnd-hidden', app.prefs.get(RENDER_BAR_PREF) !== true);
    showBar();
    app.prefs.onChange(showBar);
    rc.sun.onChange(() => this.refreshSun());
    rc.onChange(() => this.refresh());
    rc.pt.onInfo(() => this.refreshTrace());
    app.prefs.onChange(() => this.refreshSun());
    // A new or opened plan ends any sun study.
    app.store.onLoad(() => this.study?.close());
    this.refresh();
    this.refreshSun();
  }

  private refreshSun(): void {
    const st = this.rc.sun.state;
    if (!st) return;
    const night = st.light.daylight < 0.12;
    this.sunBtn.innerHTML = night ? ICONS.moon : ICONS.sun;
    this.sunBtn.classList.toggle('night', night);
    const auto = st.sun.auto;
    this.timeSlider.disabled = this.rc.sun.overriding;
    if (!this.dragging) this.timeSlider.value = String(st.sun.minutes);
    this.timeLabel.textContent = auto ? formatClock(st.sun.minutes, h24(this.app)) : 'Fixed sun';
    const p = parseDate(st.sun.date);
    this.dateLabel.textContent = p ? `${monthName(p.m)} ${p.d}` : st.sun.date;
    this.sunBtn.title = `Sun Settings… (altitude ${st.elevation.toFixed(0)}°, ${compassName(st.azimuth)})`;
  }

  refresh(): void {
    const rc = this.rc;
    const r = rc.settings;
    this.techSelect.value = r.technique;
    this.skyBtn.classList.toggle('on', r.sky);
    this.traceBtn.classList.toggle('on', rc.pt.active);
    this.studyBtn.classList.toggle('on', !!this.study);
    this.techSelect.disabled = false;
    this.refreshTrace();
  }

  // ---------------------------------------------------------------- ray tracing bar

  private refreshTrace(): void {
    const pt = this.rc.pt;
    if (!pt.active) {
      this.traceBar?.remove();
      this.traceBar = null;
      this.traceBtn.classList.remove('on');
      return;
    }
    this.traceBtn.classList.add('on');
    if (!this.traceBar) this.traceBar = this.buildTraceBar();
    const i = pt.info();
    const bar = this.traceBar;
    bar.className = `rnd-trace-bar ${i.status}`;
    const text = bar.querySelector('.rnd-trace-text')!;
    const fill = bar.querySelector<HTMLElement>('.rnd-progress > div')!;
    const pause = bar.querySelector<HTMLButtonElement>('[data-act=pause]')!;
    const secs = Math.floor(i.elapsed);
    const time = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
    switch (i.status) {
      case 'loading':
      case 'preparing':
      case 'compiling':
        text.textContent = i.message || 'Preparing…';
        break;
      case 'error':
        text.textContent = `Ray tracing failed: ${i.message ?? ''}`;
        break;
      case 'done':
        text.textContent = `Finished · ${i.samples} samples · ${time}`;
        break;
      case 'paused':
        text.textContent = `Paused · ${i.samples} / ${i.maxSamples} samples`;
        break;
      default:
        text.textContent = `Ray tracing · ${i.samples} / ${i.maxSamples} samples · ${time}`;
    }
    fill.style.width = `${Math.min(100, (i.samples / Math.max(1, i.maxSamples)) * 100)}%`;
    pause.textContent = i.status === 'done' ? 'Restart' : pt.paused ? 'Resume' : 'Pause';
  }

  private buildTraceBar(): HTMLElement {
    const bar = el('div', 'rnd-trace-bar');
    isolateKeys(bar);
    bar.addEventListener('pointerdown', (e) => e.stopPropagation());
    const btn = (label: string, act: string, fn: () => void): HTMLButtonElement => {
      const b = el('button', '', label);
      b.type = 'button';
      b.dataset.act = act;
      b.addEventListener('click', fn);
      return b;
    };
    const progress = el('div', 'rnd-progress');
    progress.append(el('div'));
    bar.append(
      el('span', 'rnd-trace-dot'),
      el('span', 'rnd-trace-text', 'Preparing…'),
      progress,
      btn('Pause', 'pause', () => {
        const pt = this.rc.pt;
        if (pt.info().status === 'done') pt.restart();
        else pt.setPaused(!pt.paused);
      }),
      btn('Save Image…', 'save', () => void openSaveImage(this.app, this.rc)),
      btn('Settings…', 'settings', () => void openRenderOptions(this.app, this.rc)),
      btn('Exit', 'exit', () => this.rc.stopRayTrace()),
    );
    this.host.append(bar);
    return bar;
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
    const i = this.app.view3d.frameHooks.indexOf(this.hook);
    if (i >= 0) this.app.view3d.frameHooks.splice(i, 1);
    this.panel.remove();
    this.clock.remove();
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
