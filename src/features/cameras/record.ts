// Walkthrough videos.
//
// Live recording (3D › Walkthroughs › Record Walkthrough): the 3D view is
// captured as you move the camera (canvas.captureStream + MediaRecorder, MP4
// where the browser records it, else WebM). Pause Recording stops capturing
// so the camera can be moved; Save Frame adds the current view while paused.
//
// Path recording (Record Walkthrough Along Path): every frame is rendered
// at a fixed time step and encoded with WebCodecs (H.264) into an MP4
// (mp4.ts), so the video is smooth at any rendering speed. Browsers without
// WebCodecs fall back to a live recording of the playback.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { formatDuration } from './math';
import { muxMp4, type Mp4Sample } from './mp4';

export type VideoSize = 'view' | '720p' | '1080p' | '2160p';
export type VideoFormat = 'mp4' | 'webm';
export type VideoQuality = 'low' | 'medium' | 'high' | 'max';

/** Record Walkthrough Options [M p.1277]. */
export interface RecordOptions {
  size: VideoSize;
  fps: number;
  quality: VideoQuality;
  format: VideoFormat;
  fileName?: string;
}

export const DEFAULT_RECORD: RecordOptions = { size: '1080p', fps: 30, quality: 'high', format: 'mp4' };

export const VIDEO_SIZES: { value: VideoSize; label: string }[] = [
  { value: 'view', label: 'Same as the 3D view' },
  { value: '720p', label: 'HD 1280 × 720' },
  { value: '1080p', label: 'Full HD 1920 × 1080' },
  { value: '2160p', label: '4K UHD 3840 × 2160' },
];

export const FRAME_RATES = [24, 25, 30, 60];

export const QUALITIES: { value: VideoQuality; label: string }[] = [
  { value: 'low', label: 'Low (small file)' },
  { value: 'medium', label: 'Medium' },
  { value: 'high', label: 'High' },
  { value: 'max', label: 'Maximum' },
];

/** Bits per pixel per frame for each quality (H.264-ish; VP9 needs a little less). */
const BPP: Record<VideoQuality, number> = { low: 0.04, medium: 0.07, high: 0.11, max: 0.18 };

/** Video bit rate for a frame size, rate and quality. */
export function bitrateFor(width: number, height: number, fps: number, quality: VideoQuality): number {
  return Math.round(Math.min(80_000_000, Math.max(1_000_000, width * height * fps * (BPP[quality] ?? BPP.high))));
}

/** Pixel size of a video: a fixed size, or the 3D view's (rounded down to even numbers for the encoder). */
export function videoSize(size: VideoSize, viewW: number, viewH: number): [number, number] {
  const fixed: Record<Exclude<VideoSize, 'view'>, [number, number]> = { '720p': [1280, 720], '1080p': [1920, 1080], '2160p': [3840, 2160] };
  if (size !== 'view') return fixed[size];
  const even = (n: number): number => Math.max(16, Math.floor(n / 2) * 2);
  return [even(viewW), even(viewH)];
}

function mediaRecorder(): typeof MediaRecorder | undefined {
  return (globalThis as { MediaRecorder?: typeof MediaRecorder }).MediaRecorder;
}

/** The MediaRecorder type to use for a format (the other format if this browser lacks it), or null. */
export function liveMime(format: VideoFormat): { mime: string; format: VideoFormat } | null {
  const MR = mediaRecorder();
  if (!MR) return null;
  const mp4 = ['video/mp4;codecs=avc1.640028', 'video/mp4;codecs=avc1', 'video/mp4'];
  const webm = ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm'];
  const order: [VideoFormat, string[]][] = format === 'mp4' ? [['mp4', mp4], ['webm', webm]] : [['webm', webm], ['mp4', mp4]];
  for (const [f, list] of order) {
    for (const t of list) {
      try {
        if (MR.isTypeSupported(t)) return { mime: t, format: f };
      } catch {
        // keep looking
      }
    }
  }
  return null;
}

/** Formats this browser can make (for the options dialogs). */
export function availableFormats(): { value: VideoFormat; label: string }[] {
  const out: { value: VideoFormat; label: string }[] = [];
  if (typeof VideoEncoder !== 'undefined' || liveMime('mp4')?.format === 'mp4') out.push({ value: 'mp4', label: 'MP4 (H.264)' });
  if (liveMime('webm')?.format === 'webm') out.push({ value: 'webm', label: 'WebM (VP9)' });
  return out.length ? out : [{ value: 'mp4', label: 'MP4 (H.264)' }];
}

function fileTypes(format: VideoFormat): { name: string; extensions: string[] }[] {
  return format === 'mp4' ? [{ name: 'MP4 video', extensions: ['mp4'] }] : [{ name: 'WebM video', extensions: ['webm'] }];
}

/** "House walkthrough" → "House walkthrough.mp4". */
export function videoFileName(title: string, format: VideoFormat): string {
  return `${title}.${format}`.replace(/[\\/:*?"<>|]/g, '-');
}

/** The document title, for default file names. */
export function docTitle(): string {
  return document.title.split(' — ')[0].replace(/[•*]/g, '').trim() || 'House';
}

/**
 * Render the 3D view at a fixed size (letterboxed on screen) while recording.
 * Returns a function that restores the normal size.
 */
export function lockRenderSize(app: App, w: number, h: number): () => void {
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

/**
 * Hide what only belongs on screen (the axes indicator, the selection
 * outline) while a video is made. Returns a function that shows them again.
 */
export function videoChrome(app: App): () => void {
  const v = app.view3d;
  const gizmo = v.axesGizmo;
  const gizmoWas = gizmo.visible;
  gizmo.visible = false;
  const highlight = v.scene.getObjectByName('selection-highlight');
  const highlightWas = highlight?.visible ?? false;
  if (highlight) highlight.visible = false;
  return () => {
    gizmo.visible = gizmoWas;
    if (highlight) highlight.visible = highlightWas;
  };
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, title: string, run: () => void): HTMLButtonElement {
  const b = el('button', '', label);
  b.type = 'button';
  b.title = title;
  b.addEventListener('click', () => {
    run();
    b.blur();
  });
  return b;
}

// ---------------------------------------------------------------------------
// Live recording

export class Recorder {
  private rec: MediaRecorder | null = null;
  private chunks: Blob[] = [];
  private started = 0;
  /** Recorded time (ms) before the last resume, and when that resume was. */
  private recordedMs = 0;
  private runningSince = 0;
  private timer = 0;
  private indicator: HTMLElement | null = null;
  private restoreSize: (() => void) | null = null;
  private restoreChrome: (() => void) | null = null;
  private fileName = 'Walkthrough.mp4';
  private format: VideoFormat = 'mp4';
  private fps = 30;
  private stopping: Promise<void> | null = null;
  private _paused = false;
  /** Called when recording starts, pauses or stops. */
  onChange: (() => void)[] = [];

  constructor(private app: App) {}

  get active(): boolean {
    return !!this.rec;
  }

  get paused(): boolean {
    return !!this.rec && this._paused;
  }

  /** Start recording the 3D view. Returns false (after telling the user) if it can't. */
  start(opts: Partial<RecordOptions> = {}): boolean {
    if (this.rec) return true;
    const app = this.app;
    const o = { ...DEFAULT_RECORD, ...opts };
    const type = liveMime(o.format);
    const canvas = app.view3d.renderer.domElement as HTMLCanvasElement & { captureStream?: (fps?: number) => MediaStream };
    if (!type || typeof canvas.captureStream !== 'function') {
      void app.ui.dialog({
        title: 'Recording is not available',
        body: 'This browser cannot record video from the 3D view (MediaRecorder is required). Use a current version of Chrome, Edge or the desktop app.',
      });
      return false;
    }
    if (app.layout !== 'split' && app.layout !== '3d' && app.layout !== 'walk') app.setLayout('3d');
    const [w, h] = videoSize(o.size, canvas.width, canvas.height);
    if (o.size !== 'view') this.restoreSize = lockRenderSize(app, w, h);
    let stream: MediaStream;
    try {
      stream = canvas.captureStream(o.fps);
      this.rec = new MediaRecorder(stream, { mimeType: type.mime, videoBitsPerSecond: bitrateFor(w, h, o.fps, o.quality) });
    } catch (err) {
      console.error(err);
      this.restoreSize?.();
      this.restoreSize = null;
      app.ui.toast('Could not start recording — see the console.', 'error');
      return false;
    }
    this.format = type.format;
    this.fps = o.fps;
    this.fileName = videoFileName((o.fileName ?? `${docTitle()} walkthrough`).replace(/\.(mp4|webm)$/i, ''), this.format);
    this.chunks = [];
    this.rec.addEventListener('dataavailable', (e) => {
      if (e.data && e.data.size > 0) this.chunks.push(e.data);
    });
    this.rec.start(250);
    this.restoreChrome = videoChrome(app);
    this._paused = false;
    this.started = performance.now();
    this.recordedMs = 0;
    this.runningSince = this.started;
    this.showIndicator();
    this.emit();
    return true;
  }

  private recordedTime(): number {
    return (this.recordedMs + (this._paused ? 0 : performance.now() - this.runningSince)) / 1000;
  }

  /** Pause Recording: stop capturing so the camera can move; again to resume. */
  togglePause(): void {
    const rec = this.rec;
    if (!rec) return;
    try {
      if (this._paused) {
        rec.resume();
        this._paused = false;
        this.runningSince = performance.now();
      } else {
        rec.pause();
        this.recordedMs += performance.now() - this.runningSince;
        this._paused = true;
      }
    } catch (err) {
      console.error(err);
    }
    this.updateIndicator();
    this.emit();
  }

  /** Save Frame: while paused, add the current view to the recording (one frame). */
  saveFrame(): void {
    const rec = this.rec;
    if (!rec || !this._paused) return;
    try {
      this.app.view3d.renderNow();
      rec.resume();
      window.setTimeout(
        () => {
          if (this.rec === rec && this._paused) rec.pause();
        },
        Math.max(1000 / this.fps, 20),
      );
      this.recordedMs += 1000 / this.fps;
      this.app.ui.setHint('Frame saved.');
      this.updateIndicator();
    } catch (err) {
      console.error(err);
    }
  }

  /** Stop recording; save the video (unless `save` is false). */
  stop(save = true): Promise<void> {
    if (this.stopping) return this.stopping;
    const rec = this.rec;
    if (!rec) return Promise.resolve();
    const seconds = this.recordedTime();
    this.stopping = new Promise<void>((resolve) => {
      rec.addEventListener(
        'stop',
        () => {
          const blob = new Blob(this.chunks, { type: this.format === 'mp4' ? 'video/mp4' : 'video/webm' });
          this.chunks = [];
          this.rec = null;
          this._paused = false;
          this.stopping = null;
          this.restoreSize?.();
          this.restoreSize = null;
          this.restoreChrome?.();
          this.restoreChrome = null;
          this.hideIndicator();
          this.emit();
          if (save && blob.size > 0) {
            void this.app.files
              .save(this.fileName, blob, fileTypes(this.format))
              .then((saved) => {
                if (saved) this.app.ui.toast(`Video saved (${formatDuration(seconds)}).`, 'success');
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
        if (this._paused) rec.resume();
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
    const box = el('div', 'cam-rec');
    box.addEventListener('pointerdown', (e) => e.stopPropagation());
    host.append(box);
    this.indicator = box;
    this.updateIndicator();
    this.timer = window.setInterval(() => {
      const t = this.indicator?.querySelector('.cam-rec-time');
      if (t) t.textContent = formatDuration(this.recordedTime());
    }, 500);
  }

  private updateIndicator(): void {
    const box = this.indicator;
    if (!box) return;
    box.classList.toggle('paused', this._paused);
    box.replaceChildren(
      el('span', 'cam-rec-dot'),
      el('span', 'cam-rec-label', this._paused ? 'PAUSED' : 'REC'),
      el('span', 'cam-rec-time', formatDuration(this.recordedTime())),
      button(this._paused ? 'Resume' : 'Pause', this._paused ? 'Resume recording' : 'Pause Recording: move the camera without recording', () => this.togglePause()),
      ...(this._paused ? [button('Save Frame', 'Add the current view to the video', () => this.saveFrame())] : []),
      button('Stop', 'Stop recording and save the video', () => void this.stop(true)),
    );
  }

  private hideIndicator(): void {
    window.clearInterval(this.timer);
    this.indicator?.remove();
    this.indicator = null;
  }
}

// ---------------------------------------------------------------------------
// Frame-by-frame rendering to MP4 (WebCodecs)

/** Can this browser encode H.264 frames itself (WebCodecs)? */
export function canEncodeOffline(): boolean {
  return typeof VideoEncoder !== 'undefined' && typeof VideoFrame !== 'undefined';
}

/** An H.264 encoder configuration this browser supports for the size, or null. */
export async function avcConfig(width: number, height: number, fps: number, bitrate: number): Promise<VideoEncoderConfig | null> {
  if (!canEncodeOffline()) return null;
  // High, Main then Baseline profile at level 5.1 (any size up to 4K at 60 fps), then lower levels.
  for (const codec of ['avc1.640033', 'avc1.4d0033', 'avc1.420033', 'avc1.640028', 'avc1.42e028', 'avc1.42001f']) {
    const config: VideoEncoderConfig = { codec, width, height, bitrate, framerate: fps, avc: { format: 'avc' }, latencyMode: 'quality' };
    try {
      const r = await VideoEncoder.isConfigSupported(config);
      if (r.supported) return r.config ?? config;
    } catch {
      // try the next one
    }
  }
  return null;
}

export interface OfflineJob {
  width: number;
  height: number;
  fps: number;
  bitrate: number;
  frames: number;
  /** Put the camera where frame `i` is and render it into the 3D view's canvas. */
  render(i: number): void;
  onProgress?(done: number): void;
  cancelled?(): boolean;
}

/**
 * Render and encode every frame of a job into an MP4. Returns null if it was
 * cancelled or this browser cannot encode H.264.
 */
export async function encodeMp4(canvas: HTMLCanvasElement, job: OfflineJob): Promise<Blob | null> {
  const config = await avcConfig(job.width, job.height, job.fps, job.bitrate);
  if (!config) return null;
  const samples: Mp4Sample[] = [];
  let avcC: Uint8Array | null = null;
  let failure: unknown = null;
  const encoder = new VideoEncoder({
    output: (chunk, meta) => {
      const desc = meta?.decoderConfig?.description;
      if (desc && !avcC) {
        if (desc instanceof ArrayBuffer) {
          avcC = new Uint8Array(desc.slice(0));
        } else {
          const view = desc as ArrayBufferView;
          avcC = new Uint8Array(view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength));
        }
      }
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      samples.push({ data, key: chunk.type === 'key' });
    },
    error: (e) => {
      failure = e;
    },
  });
  encoder.configure(config);
  const frameUs = 1e6 / job.fps;
  const keyEvery = Math.max(1, Math.round(job.fps * 2));
  try {
    for (let i = 0; i < job.frames; i++) {
      if (failure) throw failure;
      if (job.cancelled?.()) return null;
      job.render(i);
      const frame = new VideoFrame(canvas, { timestamp: Math.round(i * frameUs), duration: Math.round(frameUs) });
      try {
        encoder.encode(frame, { keyFrame: i % keyEvery === 0 });
      } finally {
        frame.close();
      }
      job.onProgress?.(i + 1);
      // Keep the encoder's queue short and let the page breathe.
      while (encoder.encodeQueueSize > 4 && !failure && !job.cancelled?.() && encoder.state === 'configured') {
        await new Promise((r) => setTimeout(r, 4));
      }
      if (i % 4 === 3) await new Promise((r) => setTimeout(r, 0));
    }
    await encoder.flush();
    if (failure) throw failure;
  } finally {
    if (encoder.state !== 'closed') encoder.close();
  }
  if (!avcC || !samples.length) throw new Error('The video encoder produced no frames.');
  const bytes = muxMp4({ width: job.width, height: job.height, fps: job.fps, avcC, samples });
  return new Blob([bytes as BlobPart], { type: 'video/mp4' });
}

/** Save a finished video, with a toast. */
export async function saveVideo(app: App, blob: Blob, fileName: string, format: VideoFormat, seconds: number): Promise<void> {
  try {
    const saved = await app.files.save(fileName, blob, fileTypes(format));
    if (saved) app.ui.toast(`Video saved (${formatDuration(seconds)}).`, 'success');
  } catch (err) {
    console.error(err);
    app.ui.toast('Could not save the video.', 'error');
  }
}
