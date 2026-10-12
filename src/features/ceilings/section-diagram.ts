// The cross-section diagram of Room Specification > Structure (Chief shows
// one beside the panel [M p.466]): the room between its floor and ceiling
// platforms, the floor above (offset on the left for clarity) and the floor
// below, with the Rough (R) and Finished (F) ceiling heights dimensioned.
// Pure: returns SVG markup; colours come from the dialog's CSS tokens so the
// diagram reads in light and dark themes.

import type { CeilingType } from './spec';

export interface SectionInput {
  /** Ceiling shape drawn schematically. */
  type: CeilingType;
  /** Heights relative to the level's floor (inches). */
  floorOffset: number;
  floorFinish: number;
  /** Floor structure under the finish (0 = a slab on grade). */
  floorStructure: number;
  /** Rough ceiling: top of the wall plates / bottom of the ceiling framing. */
  ceiling: number;
  ceilingFinish: number;
  ceilingStructure: number;
  /** Highest point of a sloped ceiling. */
  peak: number;
  /** The floor above: its finished floor and its structure, or null. */
  above: { floor: number; structure: number } | null;
  /** A floor below exists. */
  below: boolean;
  /** Dimension texts. */
  rough: string;
  finished: string;
}

const W = 300;
const H = 230;

const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** SVG markup for the diagram. */
export function sectionDiagram(s: SectionInput): string {
  const sloped = s.type === 'vaulted' || s.type === 'cathedral';
  const top = s.above ? s.above.floor + 10 : Math.max(s.peak, s.ceiling) + s.ceilingStructure + 6;
  const bottom = s.floorOffset - s.floorFinish - Math.max(s.floorStructure, 4) - (s.below ? 10 : 4);
  // Scale the heights into the drawing, leaving room for the labels.
  const y0 = 16;
  const y1 = H - 16;
  const k = (y1 - y0) / Math.max(1, top - bottom);
  const Y = (h: number): number => Math.round((y1 - (h - bottom) * k) * 10) / 10;
  const thick = (h0: number, h1: number): [number, number] => {
    // Thin layers stay visible: at least 3 px.
    const a = Y(h1);
    const b = Math.max(Y(h0), a + 3);
    return [a, b];
  };
  const xl = 40;
  const xr = 200;
  const wall = 10;
  const parts: string[] = [];
  const rect = (x: number, y: number, w: number, h: number, cls: string): void => {
    parts.push(`<rect class="${cls}" x="${x}" y="${y}" width="${w}" height="${Math.max(0, h)}"/>`);
  };
  // Floor below (just its ceiling band) and the floor platform.
  const fs = s.floorStructure > 0 ? s.floorStructure : 4;
  const [fsTop, fsBot] = thick(s.floorOffset - s.floorFinish - fs, s.floorOffset - s.floorFinish);
  const [ffTop, ffBot] = thick(s.floorOffset - s.floorFinish, s.floorOffset);
  rect(xl - wall, fsTop, xr - xl + 2 * wall, fsBot - fsTop, s.floorStructure > 0 ? 'clg-d-struct' : 'clg-d-slab');
  rect(xl, ffTop, xr - xl, ffBot - ffTop, 'clg-d-finish');
  if (s.below) parts.push(`<line class="clg-d-faint" x1="${xl - wall}" y1="${fsBot + 6}" x2="${xr + wall}" y2="${fsBot + 6}"/>`);
  // Walls up to the plates; a vault's high wall (drawn on the left) rises to the ceiling.
  const plate = Y(s.ceiling);
  const highWall = s.type === 'vaulted' ? Y(s.peak) : plate;
  rect(xl - wall, highWall, wall, fsTop - highWall, 'clg-d-wall');
  rect(xr, plate, wall, fsTop - plate, 'clg-d-wall');
  // The ceiling.
  const fin = Math.max(s.ceilingFinish, 0);
  const ceilingY = (h: number): number => Y(h);
  if (s.type === 'none') {
    parts.push(`<text class="clg-d-note" x="${(xl + xr) / 2}" y="${plate + 14}" text-anchor="middle">No ceiling</text>`);
  } else if (sloped) {
    const mid = (xl + xr) / 2;
    const peakY = ceilingY(s.peak);
    const pts =
      s.type === 'cathedral'
        ? [`${xl},${plate}`, `${mid},${peakY}`, `${xr},${plate}`]
        : [`${xl},${peakY}`, `${xr},${plate}`];
    const off = Math.max(3, fin * k);
    parts.push(`<polyline class="clg-d-ceil" points="${pts.join(' ')}"/>`);
    parts.push(`<polyline class="clg-d-ceil-fin" transform="translate(0 ${off})" points="${pts.join(' ')}"/>`);
  } else {
    const [csTop, csBot] = thick(s.ceiling, s.ceiling + Math.max(s.ceilingStructure, 2));
    const [cfTop, cfBot] = thick(s.ceiling - fin, s.ceiling);
    if (!s.above) rect(xl - wall, csTop, xr - xl + 2 * wall, csBot - csTop, 'clg-d-struct');
    rect(xl, cfTop, xr - xl, cfBot - cfTop, 'clg-d-finish');
    if (s.type === 'tray') {
      const inset = (xr - xl) * 0.22;
      const rise = Math.max(6, 12 * k);
      parts.push(`<polyline class="clg-d-ceil" points="${xl + inset},${cfBot} ${xl + inset},${cfBot - rise} ${xr - inset},${cfBot - rise} ${xr - inset},${cfBot}"/>`);
    } else if (s.type === 'coffered') {
      for (let i = 1; i < 4; i++) rect(xl + ((xr - xl) * i) / 4 - 3, cfBot, 6, 5, 'clg-d-finish');
    }
  }
  // The floor above: its platform, offset on the left for clarity.
  if (s.above) {
    const [aTop, aBot] = thick(s.above.floor - s.above.structure, s.above.floor);
    rect(xl - wall + 14, aTop, xr - xl + 2 * wall - 14, aBot - aTop, 'clg-d-struct');
    parts.push(`<text class="clg-d-note" x="${xl + 20}" y="${aTop - 3}">Floor above</text>`);
  }
  // Dimensions: R from the subfloor to the ceiling framing, F from the finished floor to the finished ceiling.
  const dim = (x: number, ya: number, yb: number, label: string, text: string, left: boolean): void => {
    const tx = left ? x - 5 : x + 5;
    const anchor = left ? ' text-anchor="end"' : '';
    parts.push(`<line class="clg-d-dim" x1="${x}" y1="${ya}" x2="${x}" y2="${yb}" marker-start="url(#clg-arrow)" marker-end="url(#clg-arrow)"/>`);
    parts.push(`<text class="clg-d-letter" x="${tx}" y="${(ya + yb) / 2 - 2}"${anchor}>${label}</text>`);
    parts.push(`<text class="clg-d-dimtext" x="${tx}" y="${(ya + yb) / 2 + 11}"${anchor}>${esc(text)}</text>`);
  };
  if (s.type !== 'none') {
    dim(xr + 26, plate, ffBot, 'R', s.rough, false);
    dim(xr - 18, plate + Math.max(3, fin * k), ffTop, 'F', s.finished, true);
  }
  const defs =
    '<defs><marker id="clg-arrow" viewBox="0 0 8 8" refX="4" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse">' +
    '<path d="M0 1 L7 4 L0 7 z" class="clg-d-arrowhead"/></marker></defs>';
  return `<svg class="clg-section" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="Room cross section: rough ceiling ${esc(s.rough)}, finished ceiling ${esc(s.finished)}">${defs}${parts.join('')}</svg>`;
}
