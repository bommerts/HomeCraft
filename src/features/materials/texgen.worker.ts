// The texture worker: renders procedural texture tiles (colour + height)
// off the main thread. Canvas-drawn generators use an OffscreenCanvas when
// the browser has one; otherwise the page renders those itself.

import { renderTile } from './generators';

interface Job {
  key: string;
  id: string;
  params: Record<string, unknown>;
  size: number;
}

const scope = self as unknown as {
  onmessage: ((e: MessageEvent<Job>) => void) | null;
  postMessage(msg: unknown, transfer?: Transferable[]): void;
};

const offscreen = typeof OffscreenCanvas !== 'undefined' ? (size: number) => new OffscreenCanvas(size, size) : undefined;

scope.onmessage = (e) => {
  const { key, id, params, size } = e.data;
  try {
    const r = renderTile(id, params, size, offscreen);
    if (!r) {
      scope.postMessage({ key, error: 'unavailable' });
      return;
    }
    scope.postMessage({ key, rgba: r.rgba, height: r.height }, [r.rgba.buffer, r.height.buffer]);
  } catch (err) {
    scope.postMessage({ key, error: String(err) });
  }
};
