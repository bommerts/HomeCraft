// Imports every feature folder (src/features/<name>/index.ts) in alphabetical
// order. Kept separate from index.ts because Vite hoists an eager glob's
// imports to the top of the file that contains it; index.ts imports the
// core-owned features first and only then this module.

import.meta.glob('./*/index.ts', { eager: true });
