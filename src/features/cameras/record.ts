// Video recording of the 3D view: canvas.captureStream + MediaRecorder
// (WebM, VP9 when available), with an on-screen REC indicator and Stop
// button. Optionally renders at a fixed video size while recording.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { formatDuration } from './math';

export type VideoSize = 'view' | '720p' | '1080p';

export const VIDEO_SIZES: { value: VideoSize; label: string }[] = [
  { value: 'view', label: 'Same as the 3D view' },
  { value: '720p', label: 'HD 1280 × 720' },
  { value: '1080p', label: 'Full HD 1920 × 1080' },
];

function sizeOf(v: VideoSize): [number, number] | null {
  return v === '720p' ? [1280, 720] : v === '1080p' ? [1920, 1080] : null;
}

/** The best WebM codec this browser can record. */
export function pickMimeType(): string | null {
  const MR = (globalThis as { MediaRecorder?: typeof MediaRecorder }).MediaRecorder;
  if (!MR) return null;
  for (const t of ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm']) {
    try {
      if (MR.isTypeSupported(t)) return t;
    } catch {
      // keep looking
    }
  }
  return null;
}

/**
 * Render the 3D view at a fixed size (letterboxed on screen) while recording.
 * Returns a function that restores the normal size.
 */
function lockRenderSize(app: App, w: number, h: number): () => void {
  const v = app.view3d;
  const r = v.renderer;
  const canvas = r.domElement;
  const prevSize = r.getSize(new THREE.Vector2());
  const prevRatio = r.getPixelRatio();
  const prevFit = canvas.style.objectFit;
  const prevBg = canvas.style.background;
  r.setPixelRatio(1);
  r.setSize(w, h, false);
  canvas.style.objectFit = 'contain';
  canvas.style.background = '#000';
  const setAspect = (aspect: number): void => {
    v.perspCamera.aspect = aspect;
    v.perspCamera.updateProjectionMatrix();
    const o = v.orthoCamera;
    if (o) {
      const half = (o.top - o.bottom) / 2;
      o.left = -half * aspect;
      o.right = half * aspect;
      o.updateProjectionMatrix();
    }
  };
  setAspect(w / h);
  return () => {
    // Back to the pane's current size (it may have changed while recording).
    const host = canvas.parentElement;
    const w2 = host && host.clientWidth > 0 ? host.clientWidth : prevSize.x;
    const h2 = host && host.clientHeight > 0 ? host.clientHeight : prevSize.y;
    r.setPixelRatio(prevRatio);
    r.setSize(w2, h2);
    canvas.style.objectFit = prevFit;
    canvas.style.background = prevBg;
    setAspect(w2 / Math.max(h2, 1));
  };
}

export class Recorder {
  private rec: MediaRecorder | null = null;
  private chunks: Blob[] = [];
  private started = 0;
  private timer = 0;
  private indicator: HTMLElement | null = null;
  private restoreSize: (() => void) | null = null;
  private fileName = 'Walkthrough.webm';
  private stopping: Promise<void> | null = null;
  /** Called when recording starts or stops. */
  onChange: (() => void)[] = [];

  constructor(private app: App) {}

  get active(): boolean {
    return !!this.rec;
  }

  /** Start recording the 3D view. Returns false (after telling the user) if it can't. */
  start(opts: { size?: VideoSize; fileName?: string; fps?: number } = {}): boolean {
    if (this.rec) return true;
    const app = this.app;
    const mime = pickMimeType();
    const canvas = app.view3d.renderer.domElement as HTMLCanvasElement & { captureStream?: (fps?: number) => MediaStream };
    if (!mime || typeof canvas.captureStream !== 'function') {
      void app.ui.dialog({
        title: 'Recording is not available',
        body: 'This browser cannot record video from the 3D view (MediaRecorder with WebM is required). Use a current version of Chrome, Edge or the desktop app.',
      });
      return false;
    }
    if (app.layout !== 'split' && app.layout !== '3d' && app.layout !== 'walk') app.setLayout('3d');
    const fixed = sizeOf(opts.size ?? 'view');
    if (fixed) this.restoreSize = lockRenderSize(app, fixed[0], fixed[1]);
    let stream: MediaStream;
    try {
      stream = canvas.captureStream(opts.fps ?? 30);
      const bits = fixed ? (fixed[0] >= 1920 ? 12_000_000 : 8_000_000) : 10_000_000;
      this.rec = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: bits });
    } catch (err) {
      console.error(err);
      this.restoreSize?.();
      this.restoreSize = null;
      app.ui.toast('Could not start recording — see the console.', 'error');
      return false;
    }
    this.fileName = opts.fileName ?? this.defaultName();
    this.chunks = [];
    this.rec.addEventListener('dataavailable', (e) => {
      if (e.data && e.data.size > 0) this.chunks.push(e.data);
    });
    this.rec.start(250);
    this.started = performance.now();
    this.showIndicator();
    this.emit();
    return true;
  }

  private defaultName(): string {
    const title = document.title.split(' — ')[0].replace(/[•*]/g, '').trim() || 'House';
    return `${title} walkthrough.webm`.replace(/[\\/:*?"<>|]/g, '-');
  }

  /** Stop recording; save the video (unless `save` is false). */
  stop(save = true): Promise<void> {
    if (this.stopping) return this.stopping;
    const rec = this.rec;
    if (!rec) return Promise.resolve();
    this.stopping = new Promise<void>((resolve) => {
      rec.addEventListener(
        'stop',
        () => {
          const blob = new Blob(this.chunks, { type: 'video/webm' });
          this.chunks = [];
          this.rec = null;
          this.stopping = null;
          this.restoreSize?.();
          this.restoreSize = null;
          this.hideIndicator();
          this.emit();
          if (save && blob.size > 0) {
            void this.app.files
              .save(this.fileName, blob, [{ name: 'WebM video', extensions: ['webm'] }])
              .then((saved) => {
                if (saved) this.app.ui.toast(`Video saved (${formatDuration((performance.now() - this.started) / 1000)}).`, 'success');
              })
              .catch((err: unknown) => {
                console.error(err);
                this.app.ui.toast('Could not save the video.', 'error');
              });
          }
          resolve();
        },
        { once: true },
      );
      try {
        rec.stop();
      } catch {
        rec.dispatchEvent(new Event('stop'));
      }
    });
    return this.stopping;
  }

  private emit(): void {
    for (const fn of this.onChange) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  private showIndicator(): void {
    const host = document.getElementById('view-pane');
    if (!host) return;
    const el = document.createElement('div');
    el.className = 'cam-rec';
    el.addEventListener('pointerdown', (e) => e.stopPropagation());
    const dot = document.createElement('span');
    dot.className = 'cam-rec-dot';
    const label = document.createElement('span');
    label.className = 'cam-rec-label';
    label.textContent = 'REC';
    const time = document.createElement('span');
    time.className = 'cam-rec-time';
    time.textContent = '0:00';
    const stop = document.createElement('button');
    stop.type = 'button';
    stop.textContent = 'Stop';
    stop.title = 'Stop recording and save the video';
    stop.addEventListener('click', () => void this.stop(true));
    el.append(dot, label, time, stop);
    host.append(el);
    this.indicator = el;
    this.timer = window.setInterval(() => {
      time.textContent = formatDuration((performance.now() - this.started) / 1000);
    }, 500);
  }

  private hideIndicator(): void {
    window.clearInterval(this.timer);
    this.indicator?.remove();
    this.indicator = null;
  }
}
