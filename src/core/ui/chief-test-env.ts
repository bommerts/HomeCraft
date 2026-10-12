// Test helper: load every registry (core commands, catalog, materials, all
// features and the Chief toolbar modules) in Vitest's node environment.
// Feature modules touch `document`/`window` at load, so a do-nothing DOM
// stub is installed first. Only for *.test.ts files.

/* eslint-disable @typescript-eslint/no-explicit-any */
export async function loadAllRegistries(): Promise<void> {
  const g = globalThis as any;
  if (!g.document) {
    const h: ProxyHandler<any> = {
      get: (_t, k) => (k === Symbol.toPrimitive ? () => '' : k === 'then' ? undefined : new Proxy(function () {}, h)),
      apply: () => new Proxy(function () {}, h),
      construct: () => new Proxy(function () {}, h),
    };
    g.document = new Proxy(function () {}, h);
    g.window = g;
    g.addEventListener = () => {};
    g.removeEventListener = () => {};
    g.requestAnimationFrame = () => 0;
    g.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
  }
  const { registerCoreCommands } = await import('../commands');
  registerCoreCommands({ newPlan: async () => {}, openPlan: async () => {}, savePlan: async () => {}, loadSample: async () => {} } as never);
  await import('../materials');
  await import('../catalog');
  await import('../editor2d');
  await import('../../features');
  await import('./chief-commands');
  await import('../edit-tools-builtin');
  // Commands main.ts adds after the features (Reference Display, Delete Objects, Input Line...).
  await import('./plan-commands');
}
