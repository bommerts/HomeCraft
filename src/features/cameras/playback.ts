// Walkthrough playback: the camera follows a walkthrough path (a centripetal
// Catmull-Rom spline at eye height, climbing stairs and ramps like the
// walk-through), looking ahead along the path, or, for orbital paths, at the
// path's focal point. Playback runs in its own view tab. A recorded path is
// rendered frame by frame at a fixed time step into an MP4 (record.ts), or
// recorded live where the browser cannot encode video itself.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { gradeOf } from '../../core/shared';
import { STEP_HEIGHT } from '../../core/view3d';
import { cameraDefaults, findPath, newPathId, pathsOf, type WalkPath } from './data';
import { formatDuration, pointAtDistance, samplePath, type SampledPath } from './math';
import {
  bitrateFor,
  canEncodeOffline,
  docTitle,
  encodeMp4,
  lockRenderSize,
  saveVideo,
  videoChrome,
  videoFileName,
  videoSize,
  type RecordOptions,
  type Recorder,
} from './record';
import type { CameraViews } from './views';

interface PathRun {
  path: WalkPath;
  sampled: SampledPath;
  /** Standing height (feet) at each sample. */
  feet: number[];
  s: number;
  yaw: number;
  pitch: number;
}

const LOOK_AHEAD = 54;

export class Player {
  private run: PathRun | null = null;
  private recording = false;
  /** Frames are being rendered one by one (the frame loop must not move the camera). */
  private manual = false;
  private hud: HTMLElement | null = null;
  private hudText: HTMLElement | null = null;
  private duration = 0;
  private elapsed = 0;
  onChange: (() => void)[] = [];

  constructor(
    private app: App,
    private views: CameraViews,
    private recorder: Recorder,
  ) {
    app.view3d.frameHooks.push((dt) => this.step(dt));
    views.escHandlers.push(() => {
      if (!this.run) return false;
      this.stop();
      return true;
    });
    views.onChange.push(() => {
      // Another view took over the 3D pane.
      if (this.run && views.active?.kind !== 'playback') this.finish(false);
    });
  }

  get active(): boolean {
    return !!this.run;
  }

  /** The walkthrough path being played, if any. */
  get playingPathId(): string | null {
    return this.run?.path.id ?? null;
  }

  /** Standing heights along a path: like walking, it climbs stairs and steps down but never jumps up a floor. */
  private feetAlong(path: WalkPath, pts: Vec2[]): number[] {
    const v = this.app.view3d;
    v.ensureBuilt();
    const level = this.app.store.level(path.levelId);
    let feet = level?.elevation ?? 0;
    // An orbital path circles the model at one height.
    if (path.focus) return pts.map(() => feet);
    const grade = gradeOf(this.app.store.data.settings);
    const out: number[] = [];
    for (const p of pts) {
      let best = -Infinity;
      const limit = feet + STEP_HEIGHT;
      for (const s of v.surfaces) {
        try {
          if (!s.contains(p)) continue;
          const h = s.heightAt(p);
          if (Number.isFinite(h) && h <= limit + 1e-6 && h > best) best = h;
        } catch {
          // ignore a failing surface
        }
      }
      if (best === -Infinity) best = grade <= limit ? grade : feet;
      feet = best;
      out.push(feet);
    }
    return out;
  }

  /**
   * Play a walkthrough path in its own view. With `record`, it is recorded:
   * rendered frame by frame to an MP4 where WebCodecs can encode it, else
   * recorded live as it plays.
   */
  playPath(pathId: string, opts: { record?: RecordOptions | null } = {}): void {
    const path = findPath(this.app.store.data, pathId);
    if (!path) return;
    this.stop();
    const sampled = samplePath(path.points, { closed: !!path.closed, step: 3 });
    if (sampled.length < 1) {
      this.app.ui.toast('This path is too short to play.', 'error');
      return;
    }
    const feet = this.feetAlong(path, sampled.pts);
    const start = pointAtDistance(sampled, 0);
    const ahead = pointAtDistance(sampled, LOOK_AHEAD);
    const yaw = Math.atan2(ahead.p.y - start.p.y, ahead.p.x - start.p.x);
    this.views.beginScripted('playback', path.name, { showCeilings: !path.focus, indoorFill: path.focus ? 0 : 0.9 }, path.id);
    const run: PathRun = { path: JSON.parse(JSON.stringify(path)) as WalkPath, sampled, feet, s: 0, yaw, pitch: ((path.pitch ?? 0) * Math.PI) / 180 };
    this.run = run;
    this.duration = sampled.length / Math.max(path.speed, 1);
    this.elapsed = 0;
    this.recording = false;
    const rec = opts.record;
    if (rec && rec.format === 'mp4' && canEncodeOffline()) {
      this.place(0);
      this.showHud(path.name, 'Rendering');
      this.emit();
      void this.renderOffline(run, rec);
      return;
    }
    if (rec) {
      this.recording = this.recorder.start({ ...rec, fileName: rec.fileName ?? path.name });
      if (!this.recording) {
        this.finish(true);
        return;
      }
    }
    this.showHud(path.name, this.recording ? 'Recording' : 'Playing');
    this.emit();
    this.place(0);
  }

  /** Render every frame of a path at a fixed time step and save the MP4. */
  private async renderOffline(run: PathRun, rec: RecordOptions): Promise<void> {
    const app = this.app;
    const v = app.view3d;
    const canvas = v.renderer.domElement;
    const [w, h] = videoSize(rec.size, canvas.width, canvas.height);
    const fps = Math.max(1, rec.fps);
    const dt = 1 / fps;
    const speed = Math.max(run.path.speed, 1);
    const length = run.sampled.length;
    const frames = Math.max(2, Math.round((length / speed) * fps) + (run.sampled.closed ? 0 : 1));
    const restore = lockRenderSize(app, w, h);
    // The video shows the model only: no axes indicator or selection outline.
    const hideChrome = videoChrome(app);
    this.manual = true;
    let blob: Blob | null = null;
    let error: unknown = null;
    try {
      blob = await encodeMp4(canvas, {
        width: w,
        height: h,
        fps,
        bitrate: bitrateFor(w, h, fps, rec.quality),
        frames,
        render: (i) => {
          if (this.run !== run) return;
          this.place(Math.min(i * dt * speed, run.sampled.closed ? length * 2 : length), i === 0 ? 1 : dt);
          v.renderNow();
        },
        onProgress: (done) => {
          if (this.hudText) this.hudText.textContent = `Frame ${done} of ${frames}`;
        },
        cancelled: () => this.run !== run,
      });
    } catch (err) {
      error = err;
      console.error('Walkthrough rendering failed', err);
    } finally {
      this.manual = false;
      hideChrome();
      restore();
    }
    const cancelled = this.run !== run;
    if (this.run === run) this.finish(true);
    if (error) {
      app.ui.toast('The walkthrough could not be rendered — see the console.', 'error');
      return;
    }
    if (!blob) {
      if (!cancelled) app.ui.toast('This browser cannot encode MP4 video here. Choose WebM to record the walkthrough live.', 'error');
      return;
    }
    await saveVideo(app, blob, videoFileName(rec.fileName ?? run.path.name, 'mp4'), 'mp4', frames / fps);
  }

  /** Stop playback (a recording made by the playback is saved; a frame-by-frame rendering is cancelled). */
  stop(): void {
    if (!this.run) return;
    this.finish(true);
  }

  private finish(exitView: boolean): void {
    const wasRecording = this.recording;
    this.run = null;
    this.recording = false;
    this.hideHud();
    if (wasRecording) void this.recorder.stop(true);
    if (exitView && this.views.active?.kind === 'playback') this.views.exit();
    this.emit();
  }

  private emit(): void {
    this.app.editor.invalidate();
    for (const fn of this.onChange) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  /** Put the camera at distance `s` along the path (turning toward where it goes, or facing its focal point). */
  private place(s: number, dt = 1 / 60): void {
    const run = this.run;
    if (!run) return;
    const v = this.app.view3d;
    const pc = v.perspCamera;
    const here = pointAtDistance(run.sampled, s);
    const i = Math.min(run.feet.length - 1, Math.max(0, here.index));
    const y = run.feet[i] + run.path.eyeHeight;
    pc.position.set(here.p.x, y, here.p.y);
    let look: THREE.Vector3;
    const focus = run.path.focus;
    if (focus) {
      look = new THREE.Vector3(focus.x, run.feet[i] + (run.path.focusHeight ?? run.path.eyeHeight), focus.y);
    } else {
      let ax: number;
      let ay: number;
      if (run.sampled.closed || s + LOOK_AHEAD <= run.sampled.length) {
        const ahead = pointAtDistance(run.sampled, s + LOOK_AHEAD).p;
        ax = ahead.x - here.p.x;
        ay = ahead.y - here.p.y;
      } else {
        ax = here.tangent.x;
        ay = here.tangent.y;
      }
      if (Math.hypot(ax, ay) > 1e-6) {
        const want = Math.atan2(ay, ax);
        let diff = want - run.yaw;
        diff = Math.atan2(Math.sin(diff), Math.cos(diff));
        // Turn smoothly toward where the path goes (frame-rate independent).
        run.yaw += diff * (1 - Math.exp(-dt * 7));
      }
      look = new THREE.Vector3(here.p.x + Math.cos(run.yaw) * 100, y + Math.tan(run.pitch) * 100, here.p.y + Math.sin(run.yaw) * 100);
    }
    pc.lookAt(look);
    v.orbit.target.copy(look);
  }

  private step(dt: number): void {
    const run = this.run;
    if (!run || this.manual) return;
    if (this.views.active?.kind !== 'playback') {
      this.finish(false);
      return;
    }
    this.elapsed += dt;
    run.s += Math.max(run.path.speed, 1) * dt;
    if (!run.sampled.closed && run.s >= run.sampled.length) {
      this.place(run.sampled.length);
      this.finish(true);
      return;
    }
    if (run.sampled.closed && this.recording && run.s >= run.sampled.length) {
      // A recorded loop ends after one lap.
      this.finish(true);
      return;
    }
    this.place(run.s, dt);
    if (this.hudText) this.hudText.textContent = `${formatDuration(this.elapsed)} / ${formatDuration(this.duration)}`;
  }

  private showHud(title: string, kindText: string): void {
    this.hideHud();
    const host = document.getElementById('view-pane');
    if (!host) return;
    const el = document.createElement('div');
    el.className = 'cam-bar cam-play';
    el.addEventListener('pointerdown', (e) => e.stopPropagation());
    const kind = document.createElement('span');
    kind.className = 'cam-bar-kind';
    kind.textContent = kindText;
    const name = document.createElement('strong');
    name.className = 'cam-bar-title';
    name.textContent = title;
    const time = document.createElement('span');
    time.className = 'cam-bar-time';
    time.textContent = kindText === 'Rendering' ? 'Starting…' : `0:00 / ${formatDuration(this.duration)}`;
    const stop = document.createElement('button');
    stop.type = 'button';
    stop.className = 'cam-bar-exit';
    stop.textContent = kindText === 'Rendering' ? 'Cancel' : 'Stop';
    stop.title = kindText === 'Rendering' ? 'Stop rendering the walkthrough' : 'Stop playback (Esc)';
    stop.addEventListener('click', () => this.stop());
    el.append(kind, name, time, stop);
    host.append(el);
    this.hud = el;
    this.hudText = time;
  }

  private hideHud(): void {
    this.hud?.remove();
    this.hud = null;
    this.hudText = null;
  }
}

/**
 * Create Orbital Walkthrough Path [M p.1265]: a circular path around a
 * camera's focal point, its radius the camera's line of sight, every frame
 * facing the focal point. Returns the new path's id.
 */
export function createOrbitalPath(app: App, cam: { position: { x: number; y: number; z: number }; target: { x: number; y: number; z: number }; levelId?: string }): string | null {
  const store = app.store;
  const center = { x: cam.target.x, y: cam.target.z };
  const dx = cam.position.x - center.x;
  const dy = cam.position.z - center.y;
  const radius = Math.max(Math.hypot(dx, dy), 24);
  const start = Math.atan2(dy, dx);
  const levels = store.data.levels;
  const level = (cam.levelId ? store.level(cam.levelId) : undefined) ?? levels.find((l) => l.elevation === 0) ?? levels[0];
  if (!level) return null;
  const n = 24;
  const points: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const a = start + (i / n) * Math.PI * 2;
    points.push({ x: Math.round((center.x + Math.cos(a) * radius) * 100) / 100, y: Math.round((center.y + Math.sin(a) * radius) * 100) / 100 });
  }
  const used = new Set(pathsOf(store.data).map((p) => p.name));
  let k = 1;
  while (used.has(`Orbital Path ${k}`)) k += 1;
  // One lap in about 30 seconds (never slower than walking pace).
  const speed = Math.max(cameraDefaults(store.data).pathSpeed, (2 * Math.PI * radius) / 30);
  const path: WalkPath = {
    id: newPathId(),
    levelId: level.id,
    name: `Orbital Path ${k}`,
    points,
    eyeHeight: Math.round((cam.position.y - level.elevation) * 100) / 100,
    speed: Math.round(speed * 100) / 100,
    closed: true,
    focus: { ...center },
    focusHeight: Math.round((cam.target.y - level.elevation) * 100) / 100,
  };
  store.commit((d) => {
    d.walkPaths ??= [];
    d.walkPaths.push(path);
  });
  return path.id;
}

/** Default file name of a path's video. */
export function pathVideoName(path: WalkPath): string {
  return `${docTitle()} ${path.name}`;
}
