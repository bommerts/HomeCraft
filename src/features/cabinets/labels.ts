// Chief Architect style automatic cabinet labels: Code + Key + Size (+ door
// swing), e.g. B24, SB36, DB18, LSB36, W3030, DCW2430, U2484, OTC3384, V36.
//
// Base cabinets: width, then depth and height only when non-standard (24" and
// 34 1/2"). Wall cabinets: width and height, then depth when not 12" (corner
// wall cabinets: when depth differs from width). Full height: width, depth
// when not 24", height. A single-door cabinet ends with its hinge side (L/R).

import type { PlacedObject } from '../../core/model';
import { cornerTypeOf, doorCount, drawersOf, kindOf, propsOf, STD } from './spec';

/** Inches as a compact label number: whole inches, else one decimal (34.5). */
export function labelNum(x: number): string {
  const r = Math.round(x * 2) / 2;
  if (Math.abs(r - Math.round(r)) < 1e-6) return String(Math.round(r));
  return r.toFixed(1);
}

function near(a: number, b: number): boolean {
  return Math.abs(a - b) < 0.05;
}

/** Hinge suffix for single-door cabinets. */
function swing(o: PlacedObject, openingWidth: number): string {
  if (doorCount(o, openingWidth) !== 1) return '';
  return (propsOf(o).hinge ?? 'right') === 'left' ? 'L' : 'R';
}

/** The automatic label of a cabinet (ignores any user label). */
export function autoLabel(o: PlacedObject): string {
  const k = kindOf(o);
  if (!k) return '';
  const W = labelNum(o.width);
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
  switch (k.type) {
    case 'base': {
      const doorsAt = o.width;
      const drawers = drawersOf(o);
      if (drawers === 0 && doorCount(o, doorsAt) === 1) return `${base('FHB')}${swing(o, doorsAt)}`;
      return `${base('B')}${swing(o, doorsAt)}`;
    }
    case 'drawer': {
      const n = drawersOf(o);
      return base(n === 3 ? 'DB' : `${n}DB`);
    }
    case 'sink':
      return `${base('SB')}${swing(o, o.width)}`;
    case 'corner':
      return cornerTypeOf(o) === 'blind' ? base('BCB') : `LSB${W}`;
    case 'end':
      return `${base('EB')}${o.mirrored ? 'L' : 'R'}`;
    case 'shelf-end':
      return `${base('RB')}${o.mirrored ? 'L' : 'R'}`;
    case 'wall':
    case 'wall-glass':
      return `${wall('W')}${swing(o, o.width)}`;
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
      return tall('U');
    case 'oven':
      return tall('OTC');
    case 'fridge':
      return tall('RTC');
    case 'vanity':
    case 'vanity-double':
      return base('V', STD.vanityDepth, STD.vanityHeight);
    case 'island':
      return `ISL${W}${labelNum(o.depth)}`;
  }
  return '';
}

/** The label shown in plan: the user's label if set, else the automatic one. */
export function displayLabel(o: PlacedObject): string {
  return o.label?.trim() || autoLabel(o);
}
