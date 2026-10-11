import { defineConfig } from 'vite';

// Relative base so the built index.html loads from file:// inside Electron.
export default defineConfig({
  base: './',
  // Separate dependency caches let several dev servers (e.g. git worktrees
  // sharing one node_modules) run at once.
  cacheDir: process.env.VITE_CACHE_DIR || 'node_modules/.vite',
  server: { port: 5173, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 1500 },
});
