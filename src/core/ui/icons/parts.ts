// Shared palette and drawing helpers for the Chief Architect style icon set.
//
// Every icon is drawn on a 20 x 20 grid (the default Chief toolbar button
// size) in a flat, colourful style. Colours are CSS custom properties with
// fallbacks, so icons render correctly anywhere; css/toolbars.css switches
// the outline and paper colours for dark mode (X18 ships dark toolbar images).

export const C = {
  line: 'var(--ic-line,#3a3f46)',
  soft: 'var(--ic-soft,#6c737c)',
  paper: 'var(--ic-paper,#ffffff)',
  blue: 'var(--ic-blue,#2a78d6)',
  blueL: 'var(--ic-blue-l,#a8cdf4)',
  red: 'var(--ic-red,#d8392b)',
  green: 'var(--ic-green,#3a9a3c)',
  greenL: 'var(--ic-green-l,#9fd27a)',
  yellow: 'var(--ic-yellow,#f2c12e)',
  orange: 'var(--ic-orange,#ea8a2a)',
  wood: 'var(--ic-wood,#d6a56c)',
  woodD: 'var(--ic-wood-d,#97642f)',
  grey: 'var(--ic-grey,#98a0a8)',
  greyL: 'var(--ic-grey-l,#dde1e6)',
  glass: 'var(--ic-glass,#c6e6fa)',
  roof: 'var(--ic-roof,#b6432d)',
  brick: 'var(--ic-brick,#c4603f)',
  concrete: 'var(--ic-concrete,#c7c3b8)',
  purple: 'var(--ic-purple,#8a5cc7)',
} as const;

/** Wrap icon content in a 20 x 20 SVG. */
export function svg(body: string): string {
  return `<svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true" focusable="false" fill="none" stroke-linejoin="round" stroke-linecap="round">${body}</svg>`;
}

// ---------------------------------------------------------------- primitives

export const p = (d: string, fill = 'none', stroke: string = C.line, w = 1): string =>
  `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${w}"/>`;

export const r = (x: number, y: number, w: number, h: number, fill: string = C.paper, stroke: string = C.line, sw = 1, rx = 0): string =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}"${rx ? ` rx="${rx}"` : ''} fill="${fill}" stroke="${stroke}" stroke-width="${sw}"/>`;

export const c = (cx: number, cy: number, rad: number, fill: string = C.paper, stroke: string = C.line, sw = 1): string =>
  `<circle cx="${cx}" cy="${cy}" r="${rad}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}"/>`;

export const l = (x1: number, y1: number, x2: number, y2: number, stroke: string = C.line, w = 1, dash = ''): string =>
  `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${stroke}" stroke-width="${w}"${dash ? ` stroke-dasharray="${dash}"` : ''}/>`;

export const t = (x: number, y: number, text: string, size = 7, fill: string = C.line, weight = 700, anchor = 'middle'): string =>
  `<text x="${x}" y="${y}" font-family="Segoe UI, Arial, sans-serif" font-size="${size}" font-weight="${weight}" text-anchor="${anchor}" fill="${fill}" stroke="none">${text}</text>`;

// ---------------------------------------------------------------- badges

/** Small green plus badge in the lower right. */
export const plus = (x = 15, y = 15, fill: string = C.green): string => c(x, y, 3.6, fill, C.paper, 0.9) + p(`M${x - 2} ${y}h4M${x} ${y - 2}v4`, 'none', '#fff', 1.3);
/** Small red minus/cross badge in the lower right. */
export const minus = (x = 15, y = 15): string => c(x, y, 3.6, C.red, C.paper, 0.9) + p(`M${x - 2} ${y}h4`, 'none', '#fff', 1.3);
export const cross = (x = 15, y = 15): string => c(x, y, 3.6, C.red, C.paper, 0.9) + p(`M${x - 1.6} ${y - 1.6}l3.2 3.2M${x + 1.6} ${y - 1.6}l-3.2 3.2`, 'none', '#fff', 1.2);
/** Small gear badge. */
export const gear = (x = 14.5, y = 14.5, s = 1): string => {
  const teeth = [0, 45, 90, 135, 180, 225, 270, 315]
    .map((a) => {
      const rad = (a * Math.PI) / 180;
      const x1 = x + Math.cos(rad) * 3.1 * s;
      const y1 = y + Math.sin(rad) * 3.1 * s;
      const x2 = x + Math.cos(rad) * 4.6 * s;
      const y2 = y + Math.sin(rad) * 4.6 * s;
      return `M${x1.toFixed(2)} ${y1.toFixed(2)}L${x2.toFixed(2)} ${y2.toFixed(2)}`;
    })
    .join('');
  return p(teeth, 'none', C.soft, 2 * s) + c(x, y, 3.3 * s, C.greyL, C.soft, 1.2 * s) + c(x, y, 1.2 * s, C.paper, C.soft, 0.8 * s);
};
/** Small blue arrow pointing in a direction ('up' | 'down' | 'left' | 'right'). */
export const arrow = (x: number, y: number, dir: 'up' | 'down' | 'left' | 'right', fill: string = C.blue, s = 1): string => {
  const pts: Record<string, string> = {
    up: `M${x} ${y - 4 * s}l${3.5 * s} ${3.5 * s}h${-2 * s}v${4 * s}h${-3 * s}v${-4 * s}h${-2 * s}z`,
    down: `M${x} ${y + 4 * s}l${3.5 * s} ${-3.5 * s}h${-2 * s}v${-4 * s}h${-3 * s}v${4 * s}h${-2 * s}z`,
    left: `M${x - 4 * s} ${y}l${3.5 * s} ${-3.5 * s}v${2 * s}h${4 * s}v${3 * s}h${-4 * s}v${2 * s}z`,
    right: `M${x + 4 * s} ${y}l${-3.5 * s} ${-3.5 * s}v${2 * s}h${-4 * s}v${3 * s}h${4 * s}v${2 * s}z`,
  };
  return p(pts[dir], fill, C.line, 0.7);
};

// ---------------------------------------------------------------- motifs

/** White sheet with a folded corner. */
export const sheet = (x = 3.5, y = 1.5, w = 12, h = 17): string =>
  p(`M${x} ${y}h${w - 4}l4 4v${h - 4}h${-w}z`, C.paper, C.line) + p(`M${x + w - 4} ${y}v4h4`, C.greyL, C.line, 0.9);

/** Small house outline (gable) with its base at (x, y). */
export const house = (x: number, y: number, s = 1, fill: string = C.paper, roofFill: string = C.roof): string =>
  p(`M${x} ${y}v${-5 * s}h${10 * s}v${5 * s}z`, fill, C.line, 0.9) +
  p(`M${x - 1.2 * s} ${y - 4.6 * s}L${x + 5 * s} ${y - 9.5 * s}L${x + 11.2 * s} ${y - 4.6 * s}z`, roofFill, C.line, 0.9) +
  r(x + 4 * s, y - 3 * s, 2 * s, 3 * s, C.woodD, 'none', 0);

/** Magnifier: glass at (cx, cy) radius rad, handle to the lower right. */
export const magnifier = (cx = 8, cy = 8, rad = 5.5, inner = ''): string =>
  p(`M${cx + rad * 0.72} ${cy + rad * 0.72}L18 18`, 'none', C.soft, 3) + c(cx, cy, rad, C.glass, C.line, 1.2) + inner;

/** Two stacked floor slabs (isometric plates). */
export const slabs = (y1 = 7, y2 = 12, fill: string = C.wood): string =>
  [y1, y2].map((y) => p(`M2 ${y}l8-3l8 3l-8 3z`, fill, C.line, 0.9) + p(`M2 ${y}v1.6l8 3l8-3V${y}`, C.woodD, C.line, 0.9)).join('');

/** Short thick wall slab in plan, horizontal, with optional face hatch. */
export const wallPlan = (y = 7, h = 6, fill: string = C.greyL, hatch: string | null = null): string =>
  r(1.5, y, 17, h, fill, C.line, 1) + (hatch ? p(Array.from({ length: 7 }, (_, i) => `M${3 + i * 2.4} ${y + h}l2 ${-h}`).join(''), 'none', hatch, 0.8) : '');

/** Plan door symbol: wall gap with a leaf and a swing arc. */
export const doorPlan = (fill: string = C.wood): string =>
  r(0.5, 13, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 13, 4, 4, C.greyL, C.line, 0.9) + p('M5.6 4.2A10.8 10.8 0 0 1 15.5 14.5', 'none', C.blue, 0.9) + r(4.5, 4, 1.8, 11, fill, C.line, 0.9);

/** Plan window symbol: wall gap with three glass lines. */
export const windowPlan = (): string =>
  r(1, 7, 4, 6, C.greyL, C.line, 0.9) + r(15, 7, 4, 6, C.greyL, C.line, 0.9) + r(5, 7, 10, 6, C.glass, C.line, 0.9) + l(5, 10, 15, 10, C.blue, 0.9) + l(5, 8.7, 15, 8.7, C.line, 0.5) + l(5, 11.3, 15, 11.3, C.line, 0.5);

/** Front-view cabinet box with a countertop. */
export const cabinet = (x: number, y: number, w: number, h: number, drawer = true, top = true): string => {
  let s = r(x, y, w, h, C.wood, C.line, 1);
  if (top) s += r(x - 0.8, y - 1.6, w + 1.6, 1.6, C.grey, C.line, 0.8);
  if (drawer) {
    s += l(x, y + 3, x + w, y + 3, C.line, 0.8) + l(x + w / 2 - 1.2, y + 1.5, x + w / 2 + 1.2, y + 1.5, C.woodD, 1);
    s += l(x + w / 2, y + 3, x + w / 2, y + h, C.line, 0.8);
    s += l(x + w / 2 - 1.3, y + 5, x + w / 2 - 1.3, y + 7, C.woodD, 1) + l(x + w / 2 + 1.3, y + 5, x + w / 2 + 1.3, y + 7, C.woodD, 1);
  }
  return s;
};

/** Staircase seen from the side, rising left to right. */
export const stairSide = (fill: string = C.wood): string =>
  p('M2 18V15h4v-3h4V9h4V6h4v12z', fill, C.line, 1) + p('M2 15h4M6 12h4M10 9h4M14 6h4', 'none', C.woodD, 0.8);

/** Hip-roof house seen at an angle. */
export const roofHouse = (): string =>
  p('M3 11v6h14v-6', C.paper, C.line) + p('M1.5 11.5L6 5h8l4.5 6.5z', C.roof, C.line) + p('M6 5l2 6.5M14 5l-2 6.5', 'none', C.line, 0.6) + r(8.5, 13.5, 3, 3.5, C.woodD, 'none', 0);

/** Dimension line with ticks and extension lines. */
export const dimLine = (y = 9): string =>
  l(2, y - 4, 2, y + 6, C.line, 0.8) + l(18, y - 4, 18, y + 6, C.line, 0.8) + l(2, y, 18, y, C.blue, 1) + p(`M0.8 ${y + 1.2}l2.4-2.4M16.8 ${y + 1.2}l2.4-2.4`, 'none', C.line, 1.2);

/** Doll-house overview: a 3D house from above at an angle. */
export const overviewHouse = (roof = true, frame = false): string => {
  let s = '';
  if (frame) {
    s += p('M3 9v7l7 3l7-3V9', 'none', C.woodD, 1) + p('M3 9l7 3l7-3M10 12v7', 'none', C.woodD, 1);
    s += p('M5 10v7M7.5 11v7M12.5 11v7M15 10v7', 'none', C.wood, 0.8);
    if (roof) s += p('M3 9l3.5-6l3.5 1.5L17 9M6.5 3L10 12', 'none', C.woodD, 1);
    return s;
  }
  s += p('M3 9v7l7 3V12z', C.greyL, C.line, 0.9) + p('M10 12v7l7-3V9z', C.paper, C.line, 0.9);
  s += p('M12.3 13.6l2.6-1.1v2.6l-2.6 1.1z', C.glass, C.line, 0.6) + p('M5 12.3l2.4 1v2.6L5 14.9z', C.glass, C.line, 0.6);
  if (roof) s += p('M3 9l3.5-6L17 9l-7 3z', C.roof, C.line, 0.9) + p('M6.5 3l10.5 6', 'none', C.line, 0.6);
  else s += p('M3 9l7-3l7 3l-7 3z', C.wood, C.line, 0.9);
  return s;
};

/** Video camera body. */
export const videoCam = (x = 2, y = 5): string =>
  r(x, y, 10, 7, C.grey, C.line, 1, 1.2) + p(`M${x + 10} ${y + 2.5}l4.5-2.5v7l-4.5-2.5z`, C.greyL, C.line, 1) + c(x + 3, y - 1.5, 2, C.greyL, C.line, 0.9) + c(x + 7.5, y - 1.5, 2, C.greyL, C.line, 0.9) + c(x + 2.5, y + 3.5, 1.1, C.red, 'none', 0);

/** Green deciduous tree. */
export const tree = (x = 10, y = 18, s = 1): string =>
  r(x - 1 * s, y - 6 * s, 2 * s, 6 * s, C.woodD, C.line, 0.7) + c(x, y - 10 * s, 6 * s, C.greenL, C.green, 1) + c(x - 2.2 * s, y - 11 * s, 2.4 * s, C.green, 'none', 0) + c(x + 2.4 * s, y - 9 * s, 2 * s, C.green, 'none', 0);

/** Rolling green hill with contour lines. */
export const hill = (): string => p('M1 17C4 9 8 6 10 6s7 4 9 11z', C.greenL, C.green, 1) + p('M5 13c2-3 4-4 5-4s3 1 5 4M8 10.5c1-1 1.6-1.4 2-1.4s1 .4 2 1.4', 'none', C.green, 0.7);

/** Ground strip used under terrain modifiers. */
export const ground = (y = 15): string => p(`M1 ${y}h18v3H1z`, C.greenL, C.green, 0.8);

/** Pencil, drawn diagonally with its tip at (x, y). */
export const pencil = (x = 4, y = 16): string =>
  p(`M${x} ${y}l1-3.5l9-9l2.5 2.5l-9 9z`, C.yellow, C.line, 0.9) + p(`M${x} ${y}l1-3.5l2.5 2.5z`, C.wood, C.line, 0.7) + p(`M${x + 11.2} ${y - 13.7}l2.5 2.5`, 'none', C.red, 1.6);

/** Paint brush / bucket for the material painter. */
export const bucket = (): string =>
  p('M4 8l6-5l6 6l-6 6z', C.greyL, C.line, 1) + p('M4 8l6 7', 'none', C.line, 0.8) + p('M16 9c1.5 2 2.5 4 1.5 5.5s-2.7.3-2.4-1.6', C.blue, C.line, 0.8) + p('M2 18h7v-2.2H2z', C.red, C.line, 0.7);
