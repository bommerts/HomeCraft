// Library window treatments (Decor/Window Treatments): dropped on a window
// they become that window's curtains or blinds (treatments.ts, sized to it
// and moving with it); dropped on a bare wall they stay a free object.

import { defineItem, type Sym } from '../define';
import { FILL, LINE } from '../pen';
import { buildBlinds, buildCurtains, resolveTreatments, TREATMENT_SLOTS, type BlindStyle, type CurtainStyle, type TreatmentRect } from '../treatments';

const CAT = 'Decor/Window Treatments';
const OUT = { fill: FILL, stroke: LINE.outline };

/** The window a free-standing treatment of W x H would cover (the model is then fitted to the box). */
function nominal(W: number, H: number, curtains: boolean): TreatmentRect {
  return curtains ? { W: Math.max(12, W - 23), H: H * 0.55, sill: H * 0.3, cw: 3.5, door: false } : { W, H: H - 1, sill: 0, cw: 0, door: true };
}

function curtainSymbol(s: Sym): void {
  const { W, D } = s;
  // Rod along the wall with the panels' folds in front of it.
  s.line(-W / 2 + 1, -D / 2 + D * 0.55, W / 2 - 1, -D / 2 + D * 0.55, LINE.center);
  for (const sx of [-1, 1]) {
    s.rect(sx < 0 ? -W / 2 : W / 2 - W * 0.2, -D / 2 + D * 0.3, sx < 0 ? -W / 2 + W * 0.2 : W / 2, D / 2, OUT);
    s.line(sx * (W / 2 - 6), -D / 2, sx * (W / 2 - 6), -D / 2 + D * 0.55, LINE.fine);
  }
}

function blindSymbol(s: Sym): void {
  const { W, D } = s;
  s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
  s.line(-W / 2, 0, W / 2, 0, LINE.fine);
}

function treatmentItem(id: string, name: string, kind: { curtains?: CurtainStyle; blinds?: BlindStyle }, W: number, D: number, H: number, elevation: number, keywords: string[]): void {
  const curtains = !!kind.curtains;
  defineItem({
    id,
    name,
    category: CAT,
    width: W,
    depth: D,
    height: H,
    elevation,
    mount: 'wall',
    slots: { ...TREATMENT_SLOTS, blind: kind.blinds === 'blinds' ? 'wood-white-oak' : TREATMENT_SLOTS.blind },
    defaultProps: { _attach: true, ...kind },
    keywords: ['window treatment', 'window', ...keywords],
    front: 'wall',
    fit: true,
    surface: false,
    build: (m) => {
      const t = resolveTreatments(kind);
      const r = nominal(m.W, m.H, curtains);
      buildCurtains(m, r, t);
      buildBlinds(m, r, t);
    },
    draw: (s) => (curtains ? curtainSymbol(s) : blindSymbol(s)),
  });
}

treatmentItem('furn-drapes-valance', 'Drapes with Valance', { curtains: 'valance' }, 96, 9, 96, 0, ['curtains', 'drapes', 'valance', 'pelmet', 'panels']);
treatmentItem('furn-sheers', 'Sheers with Drapes', { curtains: 'sheers' }, 96, 7, 96, 0, ['curtains', 'sheer', 'voile', 'drapes']);
treatmentItem('furn-cafe-curtains', 'Café Curtains', { curtains: 'cafe' }, 40, 3, 24, 36, ['curtains', 'cafe', 'kitchen', 'tier']);
treatmentItem('furn-blinds', 'Blinds, Faux Wood 2"', { blinds: 'blinds' }, 36, 3, 50, 36, ['blinds', 'wood blinds', 'venetian', 'slats']);
treatmentItem('furn-mini-blinds', 'Mini Blinds 1"', { blinds: 'mini-blinds' }, 36, 2.5, 50, 36, ['blinds', 'mini blinds', 'aluminum', 'venetian']);
treatmentItem('furn-vertical-blinds', 'Vertical Blinds', { blinds: 'vertical' }, 72, 4, 82, 0, ['blinds', 'vertical', 'patio door', 'slider', 'vanes']);
treatmentItem('furn-roller-shade', 'Roller Shade', { blinds: 'roller' }, 36, 3, 50, 36, ['shade', 'roller', 'blackout', 'blind']);
treatmentItem('furn-roman-shade', 'Roman Shade', { blinds: 'roman' }, 36, 3.5, 50, 36, ['shade', 'roman', 'fabric', 'blind']);
treatmentItem('furn-cellular-shade', 'Cellular Shade', { blinds: 'cellular' }, 36, 3, 50, 36, ['shade', 'cellular', 'honeycomb', 'blind']);
