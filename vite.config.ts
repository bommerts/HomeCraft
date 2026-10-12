import { defineConfig } from 'vite';

// Relative base so the built index.html loads from file:// inside Electron.
export default defineConfig({
  base: './',
  // Separate dependency caches let several dev servers (e.g. git worktrees
  // sharing one node_modules) run at once.
  cacheDir: process.env.VITE_CACHE_DIR || 'node_modules/.vite',
  server: { port: 5173, strictPort: true },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    chunkSizeWarningLimit: 1500,
    rollupOptions: {
      output: {
        // three.js (core and the jsm add-ons) in its own vendor chunk: app updates
        // leave it cached, and the lazy path tracer shares it instead of a copy.
        manualChunks(id) {
          const p = id.replace(/\\/g, '/');
          if (/\/node_modules\/three\/(build|src|examples)\//.test(p)) return 'three';
          return undefined;
        },
      },
    },
  },
});
