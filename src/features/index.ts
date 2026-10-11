// Imports every feature folder so its registrations run. Adding a feature is
// just adding src/features/<name>/index.ts — no shared list to edit.
// Folders load in alphabetical order; core-owned features (walls, openings,
// rooms, levels) register defaults that later folders may replace by id.

import.meta.glob('./*/index.ts', { eager: true });
