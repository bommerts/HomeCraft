// Plan hooks (no DOM): the default library on load, and consistency after every edit.

import { registerMigration, registerNormalizer } from '../../core/registry';
import { migrateWallTypes, normalizeWallTypes } from './logic';

registerMigration(migrateWallTypes);
registerNormalizer(normalizeWallTypes);
