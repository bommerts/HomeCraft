// Chief Architect style automatic cabinet labels: Code + Key + Size (+ door
// swing), e.g. B24R, SB36, 3DB18, LSB36, BCB24, BF3, W3030, DCW2430, U2484,
// OTC3384, V36 [M p.655-656].
//
// Base cabinets: width, then depth and height only when non-standard (24" and
// 34 1/2"). Wall cabinets: width and height, then depth when not 12" (corner
// wall cabinets: when depth differs from width). Full height: width, depth
// when not 24", height. A cabinet whose doors all swing the same way ends with
// its hinge side (L/R). A cabinet whose front is partly hidden by another
// cabinet at a corner is a blind corner (BC + key). Fillers are key + F.
// Shelves and partitions have no automatic label.

import type { PlacedObject } from '../../core/model';
import { cabinetFaces, type FrontContext } from './fronts';
import { cornerTypeOf, drawersOf, kindOf, propsOf, STD, type PlanLike } from './spec';

/** Inches as a compact label number: whole inches, else one decimal (34.5). */
export function labelNum(x: number): string {
  const r = Math.round(x * 2) / 2;
  if (Math.abs(r - Math.round(r)) < 1e-6) return String(Math.round(r));
  return r.toFixed(1);
}

function near(a: number, b: number): boolean {
  return Math.abs(a - b) < 0.05;
}

/** L or R when every door on the front swings the same way. */
function swing(o: PlacedObject, plan: PlanLike | undefined, ctx: FrontContext): string {
  const doors = cabinetFaces(plan, o, ctx)
    .filter((f) => (f.side ?? 'front') === 'front')
    .flatMap((f) => f.items)
    .filter((i) => i.kind === 'door');
  if (!doors.length) return '';
  const hinges = new Set(doors.map((d) => d.hinge ?? 'right'));
  if (hinges.size !== 1) return '';
  // Pairs of doors (left and right hinged) have no swing letter; a lone hinge side does.
  return [...hinges][0] === 'left' ? 'L' : 'R';
}

export interface LabelContext extends FrontContext {
  /** The cabinet is a blind corner (its front partly hidden by another cabinet). */
  blindCorner?: boolean;
}

/** The automatic label of a cabinet (ignores any user label). */
export function autoLabel(o: PlacedObject, plan?: PlanLike, ctx: LabelContext = {}): string {
  const k = kindOf(o);
  if (!k) return '';
  const W = labelNum(o.width);
  const bc = ctx.blindCorner ? 'BC' : '';
  const base = (code: string, stdDepth = STD.baseDepth, stdHeight = STD.baseHeight): string => {
    let s = `${code}${W}`;
    const depthStd = near(o.depth, stdDepth);
    const heightStd = near(o.height, stdHeight);
    if (!depthStd || !heightStd) s += labelNum(o.depth);
    if (!heightStd) s += labelNum(o.height);
    return s;
  };
  const wall = (code: string, stdDepth = STD.wallDepth): string => {
    let s = `${code}${W}${labelNum(o.height)}`;
    if (!near(o.depth, stdDepth)) s += labelNum(o.depth);
    return s;
  };
  const tall = (code: string, stdDepth = STD.tallDepth): string => {
    let s = `${code}${W}`;
    if (!near(o.depth, stdDepth)) s += labelNum(o.depth);
    return s + labelNum(o.height);
  };
  const sw = (): string => swing(o, plan, ctx);
  const face = propsOf(o).face;
  const custom = !!face?.length;
  // A front of drawers only is a drawer bank (#DB).
  const bank = custom && face!.every((r) => r.type === 'drawer') ? face!.reduce((s, r) => s + Math.max(1, r.n ?? 1), 0) : 0;
  switch (k.type) {
    case 'base': {
      if (bank) return `${bc}${base(`${bank}DB`)}`;
      const drawers = custom ? 1 : drawersOf(o);
      if (drawers === 0 && sw()) return `${bc}${base('FHB')}${sw()}`;
      return `${bc}${base('B')}${sw()}`;
    }
    case 'drawer': {
      if (custom && !bank) return `${bc}${base('B')}${sw()}`;
      const n = bank || drawersOf(o);
      return `${bc}${base(`${n}DB`)}`;
    }
    case 'sink':
      return `${bc}${base('SB')}${sw()}`;
    case 'corner':
      return cornerTypeOf(o) === 'blind' ? base('BCB') : `LSB${W}`;
    case 'end':
      return `${base('EB')}${o.mirrored ? 'L' : 'R'}`;
    case 'shelf-end':
      return `${base('RB')}${o.mirrored ? 'L' : 'R'}`;
    case 'filler':
      return k.family === 'wall' ? wall('WF') : k.family === 'tall' ? tall('UF') : base('BF');
    case 'wall':
    case 'wall-glass':
      return `${bc}${wall('W')}${sw()}`;
    case 'wall-open':
      return wall('OSW');
    case 'wall-microwave':
      return wall('W');
    case 'wall-corner': {
      let s = `DCW${W}${labelNum(o.height)}`;
      if (!near(o.depth, o.width)) s += labelNum(o.depth);
      return s;
    }
    case 'pantry':
    case 'linen':
      return `${bc}${tall('U')}`;
    case 'oven':
      return tall('OTC');
    case 'fridge':
      return tall('RTC');
    case 'vanity':
    case 'vanity-double':
      return base('V', STD.vanityDepth, STD.vanityHeight);
    case 'island':
      return `ISL${W}${labelNum(o.depth)}`;
    case 'shelf':
    case 'partition':
      return '';
  }
  return '';
}

/** The label shown in plan: the user's label if set, else the automatic one. */
export function displayLabel(o: PlacedObject, plan?: PlanLike, ctx: LabelContext = {}): string {
  return o.label?.trim() || autoLabel(o, plan, ctx);
}
