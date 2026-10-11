import { defineConfig } from 'vite';

// Relative base so the built index.html loads from file:// inside Electron.
export default defineConfig({
  base: './',
  server: { port: 5173, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 1500 },
});
