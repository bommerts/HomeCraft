// Plan hooks (no DOM): the default library on load, and consistency after every edit.

import { registerWallMergeCheck, registerWallMergeHook, registerWallMergeSpec, registerWallReverseHook } from '../../core/model';
import { registerMigration, registerNormalizer } from '../../core/registry';
import { migrateWallTypes, normalizeWallTypes, wallTypeMergeCheck, wallTypeMerged, wallTypeMergeSpec, wallTypeReversed } from './logic';

registerMigration(migrateWallTypes);
registerNormalizer(normalizeWallTypes);
registerWallMergeSpec(wallTypeMergeSpec);
registerWallMergeCheck(wallTypeMergeCheck);
registerWallMergeHook(wallTypeMerged);
registerWallReverseHook(wallTypeReversed);
