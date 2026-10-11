// Chief Architect plan layers drawn by the core:
// - "Opening Header Lines": dashed lines across each door and window on both
//   wall faces, marking the header above the opening (off by default, as in
//   Chief's Residential template).

import { add, perp, scale } from './geometry';
import { wallDir } from './model';
import { registerDrawer, registerLayer } from './registry';

registerLayer({ id: 'opening-headers', name: 'Opening Header Lines', group: 'Architectural', order: 42, visible: false });

registerDrawer({
  id: 'opening-headers',
  order: 42,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    d.with({ layer: 'opening-headers', ref: null }, () => {
      for (const o of app.store.openingsOn(level.id)) {
        const w = app.store.wall(o.wallId);
        if (!w) continue;
        const u = wallDir(w);
        const n = perp(u);
        const s0 = o.offset - o.width / 2;
        const s1 = o.offset + o.width / 2;
        for (const side of [1, -1]) {
          const off = scale(n, (side * w.thickness) / 2);
          d.line(add(add(w.a, scale(u, s0)), off), add(add(w.a, scale(u, s1)), off), { color: '#000000', width: 0.75, dash: [6, 4] });
        }
      }
    });
  },
});
