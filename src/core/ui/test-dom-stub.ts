// Just enough of `window` / `document` for UI modules that add listeners at
// load, so tests can import every registration without a browser. Import it
// before anything else in a test file. Not used by the app.

const g = globalThis as Record<string, unknown>;
const noop = (): void => undefined;
const fakeEl = (): Record<string, unknown> => ({
  style: {},
  dataset: {},
  classList: { add: noop, remove: noop, toggle: noop, contains: () => false },
  addEventListener: noop,
  removeEventListener: noop,
  append: noop,
  appendChild: noop,
  setAttribute: noop,
  getContext: () => null,
  querySelector: () => null,
  querySelectorAll: () => [],
});
if (typeof g.document === 'undefined') {
  g.document = {
    addEventListener: noop,
    removeEventListener: noop,
    createElement: fakeEl,
    createElementNS: fakeEl,
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementById: () => null,
    body: fakeEl(),
    documentElement: fakeEl(),
    title: '',
  };
}
if (typeof g.window === 'undefined') {
  g.window = Object.assign(g, { addEventListener: noop, removeEventListener: noop, setTimeout, clearTimeout, setInterval, clearInterval, devicePixelRatio: 1 });
}
if (typeof g.requestAnimationFrame === 'undefined') g.requestAnimationFrame = (fn: () => void) => setTimeout(fn, 0);
if (typeof g.localStorage === 'undefined') g.localStorage = { getItem: () => null, setItem: noop, removeItem: noop };

export {};
