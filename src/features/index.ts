// Imports every feature folder so its registrations run. Adding a feature is
// just adding src/features/<name>/index.ts — no shared list to edit.
//
// Load order: the core-owned features (walls, openings, rooms, levels) are
// imported explicitly first, so their defaults are registered before any
// other folder; ./all-features then loads every folder in alphabetical order
// (modules evaluate once, so the four core folders are not run again). The
// glob lives in its own module because Vite hoists an eager glob's imports
// above everything else in the importing file.
//
// A later registration with the same id replaces an earlier one, so any
// feature can override a core default by id (e.g. a 'ceilings' or
// 'wall-types' folder replacing a core 3D builder). Core commands
// (file.*, edit.*, view.*, help.*) are registered by core/commands.ts before
// any feature loads.

import './walls/index';
import './openings/index';
import './rooms/index';
import './levels/index';
import './all-features';
