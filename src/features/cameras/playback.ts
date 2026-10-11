// Walkthrough playback: the camera follows a walkthrough path (a centripetal
// Catmull-Rom spline at eye height, climbing stairs and ramps like the
// walk-through), looking ahead along the path; and turntable orbits around
// the model. Either can be recorded to video.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { gradeOf } from '../../core/shared';
import { STEP_HEIGHT } from '../../core/view3d';
import { findPath, type WalkPath } from './data';
import { formatDuration, pointAtDistance, samplePath, type SampledPath } from './math';
import type { Recorder, VideoSize } from './record';
import type { CameraViews } from './views';

interface PathRun {
  kind: 'path';
  path: WalkPath;
  sampled: SampledPath;
  /** Standing height (feet) at each sample. */
  feet: number[];
  s: number;
  yaw: number;
  pitch: number;
}

interface TurnRun {
  kind: 'turntable';
  center: THREE.Vector3;
  radius: number;
  height: number;
  angle0: number;
  seconds: number;
  t: number;
}

const LOOK_AHEAD = 54;

export class Player {
  private run: PathRun | TurnRun | null = null;
  private recording = false;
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
    return this.run?.kind === 'path' ? this.run.path.id : null;
  }

  /** Standing heights along a path: like walking, it climbs stairs and steps down but never jumps up a floor. */
  private feetAlong(path: WalkPath, pts: Vec2[]): number[] {
    const v = this.app.view3d;
    v.ensureBuilt();
    const level = this.app.store.level(path.levelId);
    let feet = level?.elevation ?? 0;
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

  /** Play a walkthrough path in the 3D view (optionally recording it). */
  playPath(pathId: string, opts: { record?: boolean; size?: VideoSize } = {}): void {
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
    this.views.beginScripted('playback', path.name, { showCeilings: true, indoorFill: 0.9 });
    this.run = { kind: 'path', path: JSON.parse(JSON.stringify(path)) as WalkPath, sampled, feet, s: 0, yaw, pitch: ((path.pitch ?? 0) * Math.PI) / 180 };
    this.duration = sampled.length / Math.max(path.speed, 1);
    this.begin(path.name, opts);
    this.place(0);
  }

  /** Orbit once around the model (optionally recording it). */
  turntable(opts: { seconds?: number; record?: boolean; size?: VideoSize } = {}): void {
    this.stop();
    const v = this.app.view3d;
    const b = this.views.modelBounds();
    const center = b.getCenter(new THREE.Vector3());
    // Start from the current orbit view if it looks at the model, else a framed view.
    if (v.orthoCamera || this.views.active || v.mode === 'walk') {
      this.views.perspectiveOverview();
    }
    const pc = v.perspCamera;
    const off = pc.position.clone().sub(center);
    const horizontal = Math.max(Math.hypot(off.x, off.z), 1);
    // Keep the current viewing angle above the ground (at least a little).
    const elevation = Math.max(0.08, Math.min(1.2, Math.atan2(off.y, horizontal)));
    this.views.beginScripted('playback', 'Turntable');
    const seconds = Math.max(2, opts.seconds ?? 15);
    const run: TurnRun = { kind: 'turntable', center, radius: horizontal, height: pc.position.y, angle0: Math.atan2(off.z, off.x), seconds, t: 0 };
    this.run = run;
    this.duration = seconds;
    this.begin('Turntable', opts);
    // Frame the model for the frame shape actually rendered (a fixed video size may differ from the pane).
    const sphere = b.getBoundingSphere(new THREE.Sphere());
    const vFov = THREE.MathUtils.degToRad(pc.fov);
    const hFov = 2 * Math.atan(Math.tan(vFov / 2) * pc.aspect);
    const dist = (Math.max(sphere.radius, 120) / Math.sin(Math.min(vFov, hFov) / 2)) * 1.04;
    run.radius = dist * Math.cos(elevation);
    run.height = center.y + dist * Math.sin(elevation);
  }

  private begin(title: string, opts: { record?: boolean; size?: VideoSize }): void {
    this.elapsed = 0;
    this.recording = false;
    if (opts.record) {
      const name = `${title}.webm`.replace(/[\\/:*?"<>|]/g, '-');
      this.recording = this.recorder.start({ size: opts.size, fileName: name });
      if (!this.recording) {
        this.finish(true);
        return;
      }
    }
    this.showHud(title);
    this.emit();
  }

  /** Stop playback (a recording made by the playback is saved). */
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

  private place(s: number, dt = 1 / 60): void {
    const run = this.run;
    if (!run || run.kind !== 'path') return;
    const pc = this.app.view3d.perspCamera;
    const here = pointAtDistance(run.sampled, s);
    const i = Math.min(run.feet.length - 1, Math.max(0, here.index));
    const y = run.feet[i] + run.path.eyeHeight;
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
    pc.position.set(here.p.x, y, here.p.y);
    const look = new THREE.Vector3(here.p.x + Math.cos(run.yaw) * 100, y + Math.tan(run.pitch) * 100, here.p.y + Math.sin(run.yaw) * 100);
    pc.lookAt(look);
    this.app.view3d.orbit.target.copy(look);
  }

  private step(dt: number): void {
    const run = this.run;
    if (!run) return;
    if (this.views.active?.kind !== 'playback') {
      this.finish(false);
      return;
    }
    this.elapsed += dt;
    if (run.kind === 'path') {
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
    } else {
      run.t += dt;
      const a = run.angle0 + (Math.PI * 2 * Math.min(run.t, run.seconds)) / run.seconds;
      const pc = this.app.view3d.perspCamera;
      pc.position.set(run.center.x + Math.cos(a) * run.radius, run.height, run.center.z + Math.sin(a) * run.radius);
      pc.lookAt(run.center);
      this.app.view3d.orbit.target.copy(run.center);
      if (run.t >= run.seconds) {
        this.finish(true);
        return;
      }
    }
    if (this.hudText) this.hudText.textContent = `${formatDuration(this.elapsed)} / ${formatDuration(this.duration)}`;
  }

  private showHud(title: string): void {
    this.hideHud();
    const host = document.getElementById('view-pane');
    if (!host) return;
    const el = document.createElement('div');
    el.className = 'cam-bar cam-play';
    el.addEventListener('pointerdown', (e) => e.stopPropagation());
    const kind = document.createElement('span');
    kind.className = 'cam-bar-kind';
    kind.textContent = this.recording ? 'Recording' : 'Playing';
    const name = document.createElement('strong');
    name.className = 'cam-bar-title';
    name.textContent = title;
    const time = document.createElement('span');
    time.className = 'cam-bar-time';
    time.textContent = `0:00 / ${formatDuration(this.duration)}`;
    const stop = document.createElement('button');
    stop.type = 'button';
    stop.className = 'cam-bar-exit';
    stop.textContent = 'Stop';
    stop.title = 'Stop playback (Esc)';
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
