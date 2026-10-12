import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
    // Tests that import every feature take several seconds to load on a busy machine.
    testTimeout: 30000,
  },
});
