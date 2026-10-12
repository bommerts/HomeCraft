// The feature's live services, created in init(app) and shared by the tools,
// entity types, commands and panel.

import type { Player } from './playback';
import type { Recorder } from './record';
import type { CameraViews } from './views';
import type { VRSessionManager } from './vr';

export interface CameraRuntime {
  views: CameraViews;
  recorder: Recorder;
  player: Player;
  vr: VRSessionManager;
}

let rt: CameraRuntime | null = null;

export function setRuntime(r: CameraRuntime): void {
  rt = r;
}

/** The running services (null before the feature's init ran, e.g. in unit tests). */
export function runtime(): CameraRuntime | null {
  return rt;
}
