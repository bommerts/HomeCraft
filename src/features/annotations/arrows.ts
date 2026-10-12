// Arrowhead choices shared by dimensions, leaders and arrows.

import type { ArrowStyle } from './types';

export const ARROW_OPTIONS: { value: ArrowStyle; label: string }[] = [
  { value: 'tick', label: 'Architectural tick' },
  { value: 'arrow', label: 'Filled arrow' },
  { value: 'open', label: 'Open arrow' },
  { value: 'dot', label: 'Dot' },
  { value: 'none', label: 'None' },
];
