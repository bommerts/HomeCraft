// Structure: beams (the 'beam' entity and Beam tool), library columns
// (Structure/Columns: square post, round, craftsman on a pedestal, Tuscan)
// placed floor to ceiling, and soffits (Structure/Soffits) hung from the
// ceiling. Toolbar group "Structure"; menu Build > Structure; layer 'beams'.

import { registerMigration, registerNormalizer } from '../../core/registry';
import { migrateBeams, normalizeBeams } from './beam-data';
import { autoFitNormalizer } from './fit';
import './beams';
import './columns';
import './place';
import './estimate';

export type { Beam } from './beam-data';

registerMigration(migrateBeams);
registerNormalizer(normalizeBeams);
registerNormalizer(autoFitNormalizer);
