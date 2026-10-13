// Plan hooks (no DOM): the default library on load, and consistency after every edit.

import { registerWallMergeSpec } from '../../core/model';
import { registerMigration, registerNormalizer } from '../../core/registry';
import { migrateWallTypes, normalizeWallTypes, wallTypeMergeSpec } from './logic';

registerMigration(migrateWallTypes);
registerNormalizer(normalizeWallTypes);
registerWallMergeSpec(wallTypeMergeSpec);
