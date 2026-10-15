import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
    // Tests that import every feature take several seconds to load on a busy machine.
    // Several files do that load in beforeAll (loadAllRegistries), so hooks need the
    // same allowance: run alone, a file pays the whole cold transform of src/ there.
    testTimeout: 30000,
    hookTimeout: 30000,
  },
});
