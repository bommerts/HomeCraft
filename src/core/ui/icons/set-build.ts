// Icons for the architectural, annotation, materials and terrain tools
// (Build, CAD and Terrain families). Keys are tool / command ids.

import { arrow, bucket, c, C, cabinet, cross, dimLine, doorPlan, gear, ground, hill, l, p, pencil, plus, r, roofHouse, stairSide, t, tree, wallPlan, windowPlan } from './parts';

const selectArrow = (): string => p('M5 1.5v14l3.5-3.3l2.6 6.1l2.6-1.1l-2.6-6h4.8z', C.paper, C.line, 1.1);

// ---- walls

const extWall = (): string =>
  r(1.5, 6, 17, 8, C.greyL, C.line, 1) + r(1.5, 6, 17, 2.4, C.brick, C.line, 0.8) + p('M4 6v2.4M7.5 6v2.4M11 6v2.4M14.5 6v2.4', 'none', C.paper, 0.6) + p('M1.5 11.5h17', 'none', C.wood, 1.6) + l(1.5, 14, 18.5, 14, C.line, 1);
const intWall = (): string => r(1.5, 7.5, 17, 5, C.greyL, C.line, 1) + p('M1.5 10h17', 'none', C.wood, 1.4);
const foundationWall = (): string =>
  r(5, 3, 10, 10, C.concrete, C.line, 1) + r(2, 13, 16, 4.5, C.concrete, C.line, 1) + p('M7 5h1M11 7h1M8 10h1M12 11h1M4 15h1M9 16h1M14 15h1', 'none', C.soft, 1);
const divider = (): string => l(1.5, 10, 18.5, 10, C.line, 1.4, '2.4 1.6') + c(1.5, 10, 1.1, C.paper, C.line, 0.7) + c(18.5, 10, 1.1, C.paper, C.line, 0.7);
const roomRect = (): string => r(2.5, 3.5, 15, 13, C.greenL, C.line, 2.4) + t(10, 12.5, 'R', 6, C.green, 800);
const polyRoom = (): string => p('M10 2.5l7 4v7l-7 4l-7-4v-7z', C.greenL, C.line, 2.2);
const wallTypes = (): string =>
  r(2, 2, 3.5, 16, C.brick, C.line, 0.8) + r(5.5, 2, 2, 16, C.paper, C.line, 0.6) + r(7.5, 2, 6, 16, C.wood, C.line, 0.8) + p('M7.5 5l6 2M7.5 9l6 2M7.5 13l6 2', 'none', C.woodD, 0.6) + r(13.5, 2, 2.5, 16, C.greyL, C.line, 0.7);
const glassWall = (): string => r(1.5, 7.5, 17, 5, C.glass, C.blue, 1) + l(1.5, 10, 18.5, 10, C.blue, 0.6);
const curvedWall = (fill: string = C.greyL): string => p('M2 16A10 10 0 0 1 18 16h-4a6 6 0 0 0-10 0z', fill, C.line, 1);

// ---- railings, decks, fences

// Railing: tall newel posts at the ends, a rounded handrail and thin balusters (distinct from the stud frame).
const railing = (): string =>
  p('M3 6.5Q10 3.5 17 6.5', 'none', C.woodD, 2.2) +
  p('M6.5 7v9M9 6.5v9.5M11.5 6.5v9.5M14 7v9', 'none', C.soft, 1) +
  p('M3 16h14', 'none', C.woodD, 1.2) +
  r(1.5, 4, 3, 14, C.wood, C.line, 0.8) +
  r(15.5, 4, 3, 14, C.wood, C.line, 0.8) +
  c(3, 3.3, 1.6, C.woodD, C.line, 0.6) +
  c(17, 3.3, 1.6, C.woodD, C.line, 0.6);
const deck = (): string =>
  p('M1.5 9l7-4l10 4l-7 5z', C.wood, C.line, 0.9) + p('M4 7.6l10 4M6.3 6.3l10 4', 'none', C.woodD, 0.6) + p('M11.5 14v3.5M18.5 9v3.5M1.5 9v3.5', 'none', C.woodD, 1.2) + p('M11.5 14L1.5 9', 'none', C.line, 0.8) + p('M11.5 11l7-4.5', 'none', C.woodD, 1.6);
const porch = (): string => p('M2 9h16v8H2z', C.wood, C.line, 0.9) + p('M1 9l9-6l9 6z', C.roof, C.line, 0.9) + p('M4 9v8M16 9v8', 'none', C.paper, 1.6) + p('M4 9v8M16 9v8', 'none', C.line, 0.4);
const patio = (): string => p('M1.5 7.5l8.5-4l8.5 4l-8.5 4z', C.concrete, C.line, 0.9) + p('M1.5 7.5v2.5l8.5 4l8.5-4V7.5', C.grey, C.line, 0.9) + p('M6 5.6l8.5 4M5.8 9.5l8.5-4', 'none', C.paper, 0.7);
// Slabs, piers and pads (Build > Slab).
const slab = (): string => p('M1.5 9.5l8.5-4l8.5 4l-8.5 4z', C.concrete, C.line, 0.9) + p('M1.5 9.5v2.5l8.5 4l8.5-4V9.5', C.grey, C.line, 0.9);
const slabFooting = (): string => slab() + p('M1.5 12v3.5l3 1.4v-3.5zM18.5 12v3.5l-3 1.4v-3.5z', C.concrete, C.line, 0.7);
const slabHole = (): string => slab() + p('M6.5 9.4l3.5-1.6l3.5 1.6l-3.5 1.6z', C.paper, C.red, 1);
const pierRound = (): string => p('M6 6.5v8.5a4 1.6 0 0 0 8 0V6.5', C.grey, C.line, 0.9) + p('M6 6.5a4 1.6 0 1 0 8 0a4 1.6 0 1 0-8 0z', C.concrete, C.line, 0.9);
const padSquare = (): string => p('M2 10.5l8-3.5l8 3.5l-8 3.5z', C.concrete, C.line, 0.9) + p('M2 10.5v3l8 3.5l8-3.5v-3', C.grey, C.line, 0.9);
const fence = (): string =>
  [2.5, 6.5, 10.5, 14.5].map((x) => p(`M${x} 18V6l1.5-2l1.5 2v12z`, C.paper, C.line, 0.8)).join('') + p('M1 9h18M1 14h18', 'none', C.woodD, 1.3);

// ---- cabinets

const baseCab = (): string => cabinet(3, 7, 14, 11);
const wallCab = (): string => r(3, 2, 14, 10, C.wood, C.line, 1) + l(10, 2, 10, 12, C.line, 0.8) + l(8.7, 8, 8.7, 10, C.woodD, 1) + l(11.3, 8, 11.3, 10, C.woodD, 1) + p('M1.5 2h17', 'none', C.soft, 1) + l(2, 17, 18, 17, C.grey, 1, '1.5 1');
const tallCab = (): string => r(5, 1.5, 10, 17, C.wood, C.line, 1) + l(5, 8, 15, 8, C.line, 0.8) + l(10, 1.5, 10, 18.5, C.line, 0.8) + l(8.7, 9.5, 8.7, 12, C.woodD, 1) + l(11.3, 9.5, 11.3, 12, C.woodD, 1);
const island = (): string => p('M1.5 9.5l8.5-3.5l8.5 3.5l-8.5 3.5z', C.grey, C.line, 0.9) + p('M2.5 10v5l7.5 3.2V13.4z', C.wood, C.line, 0.9) + p('M17.5 10v5L10 18.2V13.4z', C.woodD, C.line, 0.9);
const vanity = (): string => cabinet(2.5, 9, 15, 9, false) + p('M6 7.5h8l-1 1.6H7z', C.paper, C.line, 0.8) + p('M10 4.5v3', 'none', C.soft, 1.2) + p('M5.5 11v5M14.5 11v5', 'none', C.woodD, 0.8);
const soffit = (): string => p('M1.5 2.5h17', 'none', C.line, 1.2) + r(3, 2.5, 14, 6, C.paper, C.line, 1) + l(3, 12, 17, 12, C.grey, 1, '1.5 1') + p('M3 14h14v4H3z', C.greyL, C.soft, 0.6).replace('/>', ' stroke-dasharray="1.4 1"/>');
const filler = (): string => cabinet(1.5, 7, 8, 11, false) + r(9.5, 7, 3, 11, C.woodD, C.line, 0.9) + cabinet(12.5, 7, 6, 11, false);
const shelf = (): string => p('M2 5h16M2 10h16M2 15h16', 'none', C.wood, 2) + p('M2 5v12M18 5v12', 'none', C.woodD, 1);
const wallFiller = (): string => r(1.5, 3, 7, 8, C.wood, C.line, 0.9) + r(8.5, 3, 3, 8, C.woodD, C.line, 0.9) + r(11.5, 3, 7, 8, C.wood, C.line, 0.9) + p('M1 2h18', 'none', C.soft, 1) + l(2, 17, 18, 17, C.grey, 1, '1.5 1');
const tallFiller = (): string => r(2, 1.5, 6.5, 17, C.wood, C.line, 0.9) + r(8.5, 1.5, 3, 17, C.woodD, C.line, 0.9) + r(11.5, 1.5, 6.5, 17, C.wood, C.line, 0.9);
const partition = (): string => cabinet(1.5, 9, 7, 9, false) + r(8.5, 3, 2.5, 15, C.woodD, C.line, 1) + l(12, 18, 19, 18, C.grey, 1);
const customCounter = (): string => p('M1.5 8.5L6 5h12.5L14 8.5z', C.concrete, C.line, 0.9) + p('M1.5 8.5v2H14v-2', C.grey, C.line, 0.9) + p('M14 10.5V18l4.5-3.5V5', C.concrete, C.line, 0.9);
const counterHole = (): string => p('M1.5 6h17v8h-17z', C.concrete, C.line, 0.9) + r(6, 8, 8, 4, C.paper, C.line, 0.8, 1.2) + c(10, 10, 0.6, C.grey, C.line, 0.5);
const customSplash = (): string =>
  r(2, 2.5, 16, 10, C.paper, C.line, 0.9) + p('M2 5.8h16M2 9.2h16M6 2.5v3.3M10 5.8v3.4M14 2.5v3.3M6 9.2v3.3M14 9.2v3.3', 'none', C.soft, 0.6) + r(1, 12.5, 18, 2.2, C.concrete, C.line, 0.8) + r(2, 14.7, 16, 3.5, C.wood, C.line, 0.8);

// ---- doors

const hinged = (): string => doorPlan();
const doorway = (): string => r(0.5, 13, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 13, 4, 4, C.greyL, C.line, 0.9) + p('M4.5 12v6M15.5 12v6', 'none', C.red, 1.3) + p('M4.5 15h11', 'none', C.soft, 0.6).replace('/>', ' stroke-dasharray="1.4 1"/>');
const sliding = (): string => r(0.5, 8, 3.5, 4, C.greyL, C.line, 0.9) + r(16, 8, 3.5, 4, C.greyL, C.line, 0.9) + r(4, 7, 7, 1.8, C.glass, C.line, 0.8) + r(9, 11.2, 7, 1.8, C.glass, C.line, 0.8) + arrow(10, 4.2, 'right', C.blue, 0.55) + arrow(10, 15.8, 'left', C.blue, 0.55);
const pocket = (): string => r(0.5, 8, 19, 4, C.greyL, C.line, 0.9) + r(3, 9.2, 10, 1.6, C.wood, C.line, 0.7) + l(10, 8, 10, 12, C.paper, 0.6) + arrow(15.5, 5, 'left', C.blue, 0.55);
const bifold = (): string => r(0.5, 13, 3.5, 4, C.greyL, C.line, 0.9) + r(16, 13, 3.5, 4, C.greyL, C.line, 0.9) + p('M4 13l3-5l3 5l3-5l3 5', 'none', C.wood, 1.6) + p('M4 13l3-5l3 5l3-5l3 5', 'none', C.line, 0.4);
const garage = (): string => p('M2 18V6h16v12', C.greyL, C.line, 1) + [8, 10.5, 13, 15.5].map((y) => r(3.5, y - 1.8, 13, 2.2, C.paper, C.line, 0.6)).join('') + p('M1 6l9-4l9 4', 'none', C.roof, 1.4);
const fixedDoor = (): string => r(5, 1.5, 10, 17, C.wood, C.line, 1) + r(7, 3.5, 6, 6, C.glass, C.line, 0.7) + r(7, 11.5, 6, 5, C.woodD, C.line, 0.6) + p('M2 1.5v17M18 1.5v17', 'none', C.grey, 1.4);
const barn = (): string => p('M1.5 3h17', 'none', C.line, 1.6) + c(6, 4.5, 1, C.line, 'none', 0) + c(14, 4.5, 1, C.line, 'none', 0) + r(4, 5, 12, 13.5, C.wood, C.line, 1) + p('M4 5l12 13.5M16 5L4 18.5', 'none', C.woodD, 1);
const shower = (): string => r(3, 2, 14, 16, C.glass, C.blue, 1) + l(10, 2, 10, 18, C.blue, 0.7) + c(12.5, 10, 0.9, C.grey, C.line, 0.6) + p('M5 4l3 3M5 7l1.5 1.5', 'none', C.paper, 0.9);

// ---- windows

const winFront = (): string => r(4, 2.5, 12, 15, C.paper, C.line, 1) + r(5.5, 4, 9, 5.5, C.glass, C.line, 0.7) + r(5.5, 10.5, 9, 5.5, C.glass, C.line, 0.7) + p('M10 4v5.5M10 10.5V16', 'none', C.line, 0.5);
const bay = (): string => r(0.5, 13, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 13, 4, 4, C.greyL, C.line, 0.9) + p('M4.5 13L7 6h6l2.5 7', 'none', C.line, 1.2) + p('M5.5 12.5L7.6 7M12.4 7l2.1 5.5M7.5 6.5h5', 'none', C.blue, 1);
const boxWin = (): string => r(0.5, 13, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 13, 4, 4, C.greyL, C.line, 0.9) + p('M4.5 13V6h11v7', 'none', C.line, 1.2) + p('M5.5 7v5.5M14.5 7v5.5M6 6.8h8', 'none', C.blue, 1);
const bow = (): string => r(0.5, 13, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 13, 4, 4, C.greyL, C.line, 0.9) + p('M4.5 13a6.5 7.5 0 0 1 11 0', 'none', C.line, 1.2) + p('M5.6 12a5.5 6.2 0 0 1 8.8 0', 'none', C.blue, 1);
const passThrough = (): string => r(1.5, 2, 17, 16, C.greyL, C.line, 1) + r(5, 6, 10, 6, C.paper, C.line, 0.9) + p('M4 12h12', 'none', C.wood, 1.6);
const niche = (): string => r(1.5, 2, 17, 16, C.greyL, C.line, 1) + p('M6 15V8a4 4 0 0 1 8 0v7z', C.concrete, C.line, 0.9) + p('M7 13h6', 'none', C.soft, 0.8);
const skylight = (): string => p('M1 15L8 4h11l-7 11z', C.roof, C.line, 1) + p('M6.5 12.5L10 7h5l-3.5 5.5z', C.glass, C.line, 0.9) + l(8.2, 9.8, 13.2, 9.8, C.paper, 0.6);
const dormer = (): string => p('M1 17L7 6h12v11z', C.roof, C.line, 0.9) + p('M8 17v-5l3.5-4l3.5 4v5z', C.paper, C.line, 0.9) + p('M7 12.6l4.5-5.4l4.5 5.4', 'none', C.roof, 1.6) + r(10, 12.5, 3, 3, C.glass, C.line, 0.6);
const roofPlane = (): string => p('M2 15L8 4h10l-6 11z', C.roof, C.line, 1) + p('M3 6.5h6.5v-4', 'none', C.blue, 0.8) + t(6, 5.8, '6', 4, C.blue, 800) + p('M5 12.5l6-.1M7 9h6', 'none', C.paper, 0.5);
const gableLine = (): string => roofHouse() + l(10, 1, 10, 19, C.blue, 1.2, '2 1.2');
const ceilingPlane = (): string => p('M2 12l7-6h9l-7 6z', C.blueL, C.line, 1) + p('M2 12v5h9v-5', 'none', C.soft, 0.8);
const deleteRoof = (): string => roofHouse() + cross(15.5, 15.5);
const roofHole = (): string =>
  p('M1 15L8 4h11l-7 11z', C.roof, C.line, 1) +
  p('M6.5 12.5L10 7h5l-3.5 5.5z', C.paper, 'none', 0) +
  l(6.5, 12.5, 10, 7, C.line, 0.9, '1.4 0.9') +
  l(10, 7, 15, 7, C.line, 0.9, '1.4 0.9') +
  l(15, 7, 11.5, 12.5, C.line, 0.9, '1.4 0.9') +
  l(11.5, 12.5, 6.5, 12.5, C.line, 0.9, '1.4 0.9');
// Join Roof Planes: a porch plane extended up to meet the main roof along a blue line.
const joinRoof = (): string =>
  p('M1 9L10 2l9 7z', C.roof, C.line, 1) + p('M3 18L6 11h11l-3 7z', C.roof, C.line, 1) + l(5, 12.5, 15.5, 12.5, C.blue, 1.3) + p('M10.5 17v-3.6M9 15l1.5-1.6L12 15', 'none', C.blue, 1);

// ---- stairs

const stairsPlan = (kind: 'straight' | 'l' | 'u' | 'curve' | 'winder' | 'spiral'): string => {
  switch (kind) {
    case 'straight':
      return stairSide();
    case 'l':
      return r(2, 9, 9, 9, C.wood, C.line, 0.9) + r(11, 2, 7, 16, C.wood, C.line, 0.9) + p('M4.2 9v9M6.4 9v9M8.6 9v9M11 5h7M11 8h7M11 11h7', 'none', C.woodD, 0.7) + r(11, 12, 7, 6, C.wood, C.line, 0.9) + arrow(14.5, 4.5, 'up', C.blue, 0.4);
    case 'u':
      return r(2, 5, 7, 13, C.wood, C.line, 0.9) + r(11, 5, 7, 13, C.wood, C.line, 0.9) + r(2, 1.5, 16, 3.5, C.wood, C.line, 0.9) + p('M2 8h7M2 11h7M2 14h7M11 8h7M11 11h7M11 14h7', 'none', C.woodD, 0.7) + arrow(14.5, 16, 'down', C.blue, 0.4);
    case 'curve':
      return p('M3 18A15 15 0 0 1 18 3v5A10 10 0 0 0 8 18z', C.wood, C.line, 1) + p('M4.3 13.3l4.6 1.5M6.8 9l3.8 2.8M10.4 6l2.4 4M14.2 3.6l1 4.7', 'none', C.woodD, 0.7);
    case 'winder':
      return r(2, 9, 8, 9, C.wood, C.line, 0.9) + r(10, 2, 8, 16, C.wood, C.line, 0.9) + p('M10 18L18 10M10 18l3.5-8M10 18l8-3M2 12h8M2 15h8M10 7h8M10 4.5h8', 'none', C.woodD, 0.7);
    case 'spiral':
      return c(10, 10, 8, C.wood, C.line, 1) + c(10, 10, 1.6, C.grey, C.line, 0.8) + p('M10 10V2M10 10l5.7-5.7M10 10h8M10 10l5.7 5.7M10 10v8M10 10l-5.7 5.7', 'none', C.woodD, 0.7);
  }
};
const landing = (): string => p('M2 9l8-4l8 4l-8 4z', C.wood, C.line, 0.9) + p('M2 9v3l8 4l8-4V9', C.woodD, C.line, 0.9);
const ramp = (): string => p('M2 17h16V7z', C.concrete, C.line, 1) + arrow(9, 9.5, 'up', C.blue, 0.5).replace('<path', '<path transform="rotate(58 9 9.5)"');

// ---- framing

// Stud wall frame: double top plate, a header over an opening, studs and a diagonal brace.
const studFrame = (): string =>
  p('M1.5 2.5h17M1.5 4.5h17M1.5 17.5h17', 'none', C.woodD, 1.6) +
  p('M2.5 4.5v13M17.5 4.5v13M7 4.5v13', 'none', C.wood, 1.8) +
  r(9.5, 5.5, 6.5, 2.5, C.woodD, C.line, 0.6) +
  p('M10 8v9.5M15.5 8v9.5', 'none', C.wood, 1.6) +
  p('M2.5 16.5L7 6', 'none', C.red, 1.1);
const beam = (): string => p('M1.5 8l4-3h13l-4 3z', C.wood, C.line, 0.9) + p('M1.5 8h13v5h-13z', C.wood, C.line, 0.9) + p('M14.5 8l4-3v5l-4 3z', C.woodD, C.line, 0.9) + p('M3 10.5h10', 'none', C.woodD, 0.6);
const post = (): string => p('M7 4l2-1.5h4L11 4z', C.wood, C.line, 0.9) + r(7, 4, 4, 14, C.wood, C.line, 0.9) + p('M11 4l2-1.5v14L11 18z', C.woodD, C.line, 0.9) + p('M8 7v8', 'none', C.woodD, 0.6);
const framingPlan = (): string => r(1.5, 1.5, 17, 17, C.paper, C.line, 1) + p('M4.5 1.5v17M7.5 1.5v17M10.5 1.5v17M13.5 1.5v17M16.5 1.5v17', 'none', C.wood, 1.2);

// ---- electrical

const outlet = (): string => r(4, 2, 12, 16, C.paper, C.line, 1, 2) + r(7, 4.5, 6, 4.5, C.greyL, C.line, 0.7, 2) + r(7, 11, 6, 4.5, C.greyL, C.line, 0.7, 2) + p('M8.6 5.6v2.2M11.4 5.6v2.2M8.6 12.1v2.2M11.4 12.1v2.2', 'none', C.line, 1);
const switchPlate = (): string => r(4, 2, 12, 16, C.paper, C.line, 1, 2) + r(8, 5.5, 4, 9, C.greyL, C.line, 0.8, 1) + r(8.6, 6.2, 2.8, 4, C.paper, C.line, 0.7, 1);
const light = (): string => c(10, 8.5, 5.5, C.yellow, C.orange, 1) + p('M7.8 11.5c0-2 1-3 2.2-4.5c1.2 1.5 2.2 2.5 2.2 4.5', 'none', C.orange, 0.8) + r(7.5, 13.5, 5, 3.5, C.grey, C.line, 0.8) + l(8, 18.5, 12, 18.5, C.line, 1.1);
const wire = (): string => p('M3 15C3 6 17 14 17 5', 'none', C.blue, 1.3).replace('/>', ' stroke-dasharray="2.2 1.4"/>') + c(3, 15, 2, C.paper, C.line, 0.8) + c(17, 5, 2, C.yellow, C.line, 0.8);
const autoOutlets = (): string => outlet() + c(15.5, 4.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 6.3, 'A', 5, '#fff', 800);
const autoLights = (): string => light() + c(15.5, 4.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 6.3, 'A', 5, '#fff', 800);
const elecSchedule = (): string => r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + c(14, 12, 3, C.yellow, C.orange, 0.8);

// ---- plumbing and HVAC

const pipe = (color: string = C.blue): string => p('M2 5h8a4 4 0 0 1 4 4v9', 'none', C.line, 4.4) + p('M2 5h8a4 4 0 0 1 4 4v9', 'none', color, 2.6) + r(1, 3, 2, 4, C.grey, C.line, 0.6) + r(12, 16, 4, 2, C.grey, C.line, 0.6);
const duct = (color: string = C.grey): string => r(1.5, 6, 17, 8, color, C.line, 1) + p('M5 10h8', 'none', C.blue, 1.4) + p('M11.5 8l2.5 2l-2.5 2', 'none', C.blue, 1.4);
const flexDuct = (): string => p('M2 12c3-6 6 2 9-3s5-2 7-5', 'none', C.line, 5) + p('M2 12c3-6 6 2 9-3s5-2 7-5', 'none', C.greyL, 3.6) + p('M4 9.5v3M7 8.3v3M10 9v3M13 7.3v3M16 5v3', 'none', C.soft, 0.6);
const connect = (): string => r(2, 2, 6, 6, C.paper, C.line, 0.9, 1) + r(12, 12, 6, 6, C.paper, C.line, 0.9, 1) + p('M8 5h5v7', 'none', C.blue, 1.6);

// ---- dimensions and annotation

const endToEnd = (): string => dimLine(9) + l(10, 5, 10, 15, C.line, 0.8) + p('M8.8 10.2l2.4-2.4', 'none', C.line, 1.2);
const interiorDim = (): string => p('M2 3v14M18 3v14', 'none', C.line, 2) + l(3, 10, 17, 10, C.blue, 1) + p('M3 10l2.5-2M3 10l2.5 2M17 10l-2.5-2M17 10l-2.5 2', 'none', C.blue, 1);
const angular = (): string => p('M3 17h15M3 17L14 4', 'none', C.line, 1.1) + p('M12 17A9 9 0 0 0 9.5 9.6', 'none', C.blue, 1.1) + t(14, 14.5, '°', 7, C.blue, 800);
const tape = (): string => c(8, 10, 6.5, C.yellow, C.line, 1) + c(8, 10, 2.3, C.greyL, C.line, 0.8) + p('M14 13h5v3h-5z', C.yellow, C.line, 0.8) + p('M15.5 13v1.4M17 13v1.4', 'none', C.line, 0.6);
const autoExt = (): string => r(5, 6, 10, 9, C.greyL, C.line, 1) + p('M2 3v4M18 3v4M2 4.5h16', 'none', C.blue, 0.9) + p('M2 19v-4M2 17h3', 'none', C.blue, 0.9) + c(15.5, 15.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 17.3, 'A', 5, '#fff', 800);
const autoInt = (): string => r(2, 2, 16, 16, C.paper, C.line, 1.6) + l(3, 10, 17, 10, C.blue, 1) + p('M3 10l2-1.6M3 10l2 1.6M17 10l-2-1.6M17 10l-2 1.6', 'none', C.blue, 1) + c(15, 15, 3, C.blue, C.paper, 0.8) + t(15, 16.6, 'A', 4.5, '#fff', 800);
const textA = (): string => t(9, 16, 'A', 15, C.line, 700).replace('font-family="Segoe UI, Arial, sans-serif"', 'font-family="Georgia, Times New Roman, serif"') + l(16, 4, 16, 17, C.blue, 1.2);
const richText = (): string => t(7, 15, 'A', 12, C.line, 700).replace('font-family="Segoe UI, Arial, sans-serif"', 'font-family="Georgia, Times New Roman, serif"') + t(14.5, 15, 'a', 9, C.red, 700).replace('font-family="Segoe UI, Arial, sans-serif"', 'font-family="Georgia, Times New Roman, serif"') + l(2, 17.5, 18, 17.5, C.blue, 1);
const callout = (): string => c(12, 8, 6, C.paper, C.line, 1) + l(6, 8, 18, 8, C.line, 0.8) + t(12, 6.8, '1', 4.5, C.line, 800) + t(12, 12.6, 'A2', 4, C.line, 800) + p('M6.5 11L2 18', 'none', C.line, 1) + c(2, 18, 0.9, C.line, 'none', 0);
const marker = (): string => p('M5 4.5h10l3 5.5l-3 5.5H5L2 10z', C.paper, C.line, 1) + t(10, 12.3, 'M1', 6, C.blue, 800);
const textArrow = (): string => p('M3 17L15 5', 'none', C.line, 1.2) + p('M15 5l-5 1.5l3.5 3.5z', C.line, C.line, 0.8) + t(5, 9, 'T', 7, C.blue, 800);
const north = (): string => c(10, 11, 7, C.paper, C.line, 1) + p('M10 3.5l3.2 10.5L10 12l-3.2 2z', C.red, C.line, 0.8) + p('M10 3.5V12l-3.2 2z', C.paper, C.line, 0.6) + t(10, 19.5, 'N', 5, C.line, 800);
const cloud = (): string => p('M5 15a2.5 2.5 0 0 1-1-4.6a2.6 2.6 0 0 1 2.6-3.8a3 3 0 0 1 5.4-1.2a2.8 2.8 0 0 1 4.6 2a2.5 2.5 0 0 1 .8 4.6a2.4 2.4 0 0 1-3.2 2.8a2.8 2.8 0 0 1-4.6.4a2.6 2.6 0 0 1-4.6-.2z', C.paper, C.red, 1.2);

// ---- CAD

const cadLine = (): string => pencil(5, 17) + l(2, 18, 9, 18, C.line, 0.9) + r(1, 17, 2, 2, C.blue, 'none', 0);
const polyline = (): string => p('M2 16l4-9l6 5l6-9', 'none', C.line, 1.2) + [
  [2, 16],
  [6, 7],
  [12, 12],
  [18, 3],
].map(([x, y]) => r(x - 1.2, y - 1.2, 2.4, 2.4, C.blue, C.line, 0.5)).join('');
const arc = (): string => p('M2 16A9 9 0 0 1 18 12', 'none', C.line, 1.3) + r(0.8, 14.8, 2.4, 2.4, C.blue, C.line, 0.5) + r(16.8, 10.8, 2.4, 2.4, C.blue, C.line, 0.5) + r(8.8, 5.6, 2.4, 2.4, C.blue, C.line, 0.5);
const cadRect = (): string => r(2.5, 4.5, 15, 11, 'none', C.line, 1.3) + [
  [2.5, 4.5],
  [17.5, 4.5],
  [2.5, 15.5],
  [17.5, 15.5],
].map(([x, y]) => r(x - 1.2, y - 1.2, 2.4, 2.4, C.blue, C.line, 0.5)).join('');
const cadCircle = (): string => c(10, 10, 7.5, 'none', C.line, 1.3) + c(10, 10, 1, C.blue, 'none', 0) + l(10, 10, 17.5, 10, C.blue, 0.8, '1.4 1');
const cadBox = (): string => r(3, 3, 14, 14, C.blueL, C.line, 1.2) + p('M3 3l14 14M17 3L3 17', 'none', C.soft, 0.6);

// ---- painter

const eyedropper = (): string => p('M3 17l1-3.5l8-8l2.5 2.5l-8 8z', C.glass, C.line, 0.9) + p('M12 5.5l2-2a1.8 1.8 0 0 1 2.5 2.5l-2 2', C.grey, C.line, 0.9) + p('M3 17l1-3.5l2.5 2.5z', C.blue, C.line, 0.6);

// ---- terrain and plants

const terrainPerimeter = (): string => p('M2 5l6-3l10 3l-1 11l-9 2l-6-4z', C.greenL, C.green, 1).replace('/>', ' stroke-dasharray="2.2 1.2"/>') + p('M5 11c3-3 6-3 9 0', 'none', C.green, 0.7);
const elevPoint = (): string => ground(15) + p('M10 15V5', 'none', C.line, 1) + c(10, 5, 2.4, C.red, C.line, 0.8) + t(15.5, 9, '+2', 5, C.line, 800);
const elevLine = (): string => ground(15) + p('M2 11c4-3 12 0 16-4', 'none', C.red, 1.2) + [2, 7, 12, 18].map((x, i) => c(x, [11, 8.8, 9.3, 7][i], 1.3, C.red, C.line, 0.6)).join('');
const hillMod = (): string => ground(15) + p('M2 15c3-9 13-9 16 0z', C.greenL, C.green, 1) + arrow(10, 5, 'up', C.blue, 0.5);
const valleyMod = (): string => p('M1 8h18v10H1z', C.greenL, C.green, 0.8) + p('M2 8c3 9 13 9 16 0z', C.paper, C.green, 1) + arrow(10, 11, 'down', C.blue, 0.5);
const raisedMod = (): string => ground(15) + p('M3 15l2-6h10l2 6z', C.greenL, C.green, 1) + p('M5 9h10', 'none', C.green, 1.4);
const loweredMod = (): string => p('M1 7h18v11H1z', C.greenL, C.green, 0.8) + p('M3 7l2 6h10l2-6z', C.concrete, C.green, 1);
const flatMod = (): string => ground(15) + p('M2 15c1-3 3-3 4-3h8c1 0 3 0 4 3z', C.greenL, C.green, 1) + p('M6 12h8', 'none', C.blue, 1.6);
const paved = (): string => p('M2 6l5-3h11l-2 11H4z', C.grey, C.line, 1) + p('M5 6.5h10M4.5 10h10', 'none', C.paper, 0.6);
const path = (): string => p('M1 1h18v18H1z', C.greenL, C.green, 0.8) + [
  [5, 15],
  [9, 11],
  [12, 7],
  [16, 4],
].map(([x, y]) => `<ellipse cx="${x}" cy="${y}" rx="2.4" ry="1.6" fill="${C.concrete}" stroke="${C.line}" stroke-width="0.7"/>`).join('');
const driveway = (): string => p('M5 18L8 2h4l3 16z', '#5d6168', C.line, 1) + p('M10 4v2.5M10 9v2.5M10 14v2.5', 'none', C.yellow, 1);
const sidewalk = (): string => p('M2 6h16v8H2z', C.concrete, C.line, 1) + p('M6 6v8M10 6v8M14 6v8', 'none', C.soft, 0.8);
const propertyLine = (): string => p('M2 17L18 3', 'none', C.red, 1.4).replace('/>', ' stroke-dasharray="5 1.5 1 1.5"/>') + c(2, 17, 1.4, C.paper, C.red, 0.8) + c(18, 3, 1.4, C.paper, C.red, 0.8) + t(7, 6.5, 'N45°', 4.5, C.line, 700);
const buildTerrain = (): string => hill() + gear(15.5, 15.5, 0.7);
const terrainSpec = (): string => hill() + r(11, 1.5, 8, 6, C.paper, C.line, 0.7) + l(12.5, 3.5, 17.5, 3.5, C.soft, 0.6) + l(12.5, 5.5, 16, 5.5, C.soft, 0.6);
const growPlants = (): string => tree(8, 18, 0.8) + arrow(16, 8, 'up', C.green, 0.7);

export const BUILD_ICONS: Record<string, string> = {
  select: selectArrow(),
  'place-object': p('M3 18v-7h4.5v-4h9v11z', C.wood, C.line, 0.9) + p('M3 11h13.5', 'none', C.woodD, 0.7) + plus(15.5, 4.5),
  // Wall family
  wall: extWall(),
  'interior-wall': intWall(),
  'wall.foundation': foundationWall(),
  'wall.pony': r(1.5, 4, 17, 6, C.greyL, C.line, 0.9) + r(1.5, 10, 17, 7, C.concrete, C.line, 0.9),
  'wall.glass': glassWall(),
  'wall.half': r(1.5, 10, 17, 5, C.greyL, C.line, 1) + p('M1.5 10h17', 'none', C.wood, 2),
  divider: divider(),
  'wall.curvedExterior': curvedWall(C.brick),
  'wall.curvedInterior': curvedWall(),
  'room-rect': roomRect(),
  'room.polygon': polyRoom(),
  'wall.hatching': wallPlan(7, 6, C.paper, C.soft),
  'wall.fixConnections': p('M2 14h8V4', 'none', C.line, 3) + c(10, 14, 2.6, C.green, C.paper, 0.8),
  // The registered wall tools and commands (features/walls, features/wall-types)
  'foundation-wall': foundationWall(),
  'slab-footing': r(1, 5, 18, 3, C.greyL, C.line, 0.8) + r(4, 8, 12, 9, C.concrete, C.line, 1) + p('M6 10h1M10 12h1M13 10h1M7 14.5h1M12 15h1', 'none', C.soft, 1),
  'pony-wall': r(1.5, 4, 17, 6, C.greyL, C.line, 0.9) + r(1.5, 10, 17, 7, C.concrete, C.line, 0.9),
  'glass-wall': glassWall(),
  'half-wall': r(1.5, 10, 17, 5, C.greyL, C.line, 1) + p('M1.5 10h17', 'none', C.wood, 2),
  'curved-wall': curvedWall(C.brick),
  'curved-interior-wall': curvedWall(),
  'curved-foundation-wall': curvedWall(C.concrete),
  'curved-pony-wall': curvedWall(C.concrete) + p('M5.5 13.2A7.5 7.5 0 0 1 14.5 13.2', 'none', C.line, 0.7),
  'glass-pony-wall': r(1.5, 4, 17, 6, C.glass, C.blue, 0.9) + r(1.5, 10, 17, 7, C.greyL, C.line, 0.9),
  'curved-half-wall': curvedWall(C.greyL) + p('M2 16A10 10 0 0 1 18 16', 'none', C.wood, 1.4),
  'polygon-room': polyRoom(),
  'walls.polygonRoom': polyRoom(),
  'wall-hatching': wallPlan(7, 6, C.paper, C.soft),
  'wall-material-region': r(2, 2.5, 16, 15, C.greyL, C.line, 1) + r(4, 9, 12, 7, C.brick, C.line, 0.8) + p('M4 11.5h12M4 14h12M8 9v2.5M12 11.5v2.5M8 14v2', 'none', C.paper, 0.6),
  'walls.fixConnections': p('M2 14h8V4', 'none', C.line, 3) + c(10, 14, 2.6, C.green, C.paper, 0.8),
  'build.rebuild': wallPlan(4, 6) + gear(15.5, 15.5, 0.7),
  'wallTypes.edit': wallTypes(),
  // Railing and deck
  railing: railing(),
  'railing.deck': railing() + p('M1 18h18', 'none', C.wood, 2),
  'deck-railing': railing() + p('M1 18h18', 'none', C.wood, 2),
  slab: slab(),
  'slab-with-footing': slabFooting(),
  'slab-hole': slabHole(),
  'pier-round': pierRound(),
  'pad-square': padSquare(),
  deck: deck(),
  porch: porch(),
  patio: patio(),
  'site-fence': fence(),
  // Cabinets
  'cabinet-base': baseCab(),
  'cabinet-wall': wallCab(),
  'cabinet-tall': tallCab(),
  'cabinet-island': island(),
  'cabinet-vanity': vanity(),
  'cabinet.filler': filler(),
  soffit: soffit(),
  'cabinet.shelf': shelf(),
  'cabinet-filler': filler(),
  'wall-filler': wallFiller(),
  'tall-filler': tallFiller(),
  shelf: shelf(),
  partition: partition(),
  'custom-countertop': customCounter(),
  'counter-hole': counterHole(),
  'custom-backsplash': customSplash(),
  'cabinets.defaults': baseCab() + gear(16, 4.5, 0.75),
  'cabinets.schedule': r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + r(12, 9.5, 5, 6, C.wood, C.line, 0.7),
  'cabinets.library': baseCab() + plus(16, 4.5, C.blue),
  // Doors
  door: hinged(),
  'place-opening': hinged(),
  // Show Open / Show Closed in 2D and 3D (door and window edit tools)
  'dwl.showOpen2d': hinged() + t(15.5, 6, '2D', 6, C.blue, 800),
  // Make / Explode Mulled Unit
  'dwl.makeMulled': r(1.5, 4, 8, 13, C.paper, C.line, 0.9) + r(10.5, 4, 8, 13, C.paper, C.line, 0.9) + r(3, 5.5, 5, 10, C.glass, C.line, 0.6) + r(12, 5.5, 5, 10, C.glass, C.line, 0.6) + r(8.5, 3, 3, 15, C.wood, C.line, 0.8),
  'dwl.explodeMulled': r(0.5, 4, 7, 13, C.paper, C.line, 0.9) + r(12.5, 4, 7, 13, C.paper, C.line, 0.9) + r(2, 5.5, 4, 10, C.glass, C.line, 0.6) + r(14, 5.5, 4, 10, C.glass, C.line, 0.6) + arrow(10, 10.5, 'left', C.blue, 0.45) + arrow(10, 10.5, 'right', C.blue, 0.45),
  'dwl.showClosed2d': r(0.5, 11, 4, 4, C.greyL, C.line, 0.9) + r(15.5, 11, 4, 4, C.greyL, C.line, 0.9) + r(4.5, 12.2, 11, 1.6, C.wood, C.line, 0.7) + t(10, 7, '2D', 6, C.blue, 800),
  'dwl.showOpen3d': r(2.5, 3, 9, 15, C.greyL, C.line, 0.9) + p('M2.5 3l6 2.5v13.5l-6-1z', C.wood, C.line, 0.9) + t(15.5, 7, '3D', 6, C.blue, 800),
  'dwl.showClosed3d': r(2.5, 3, 9, 15, C.wood, C.line, 0.9) + c(9.5, 11, 0.8, C.yellow, C.line, 0.5) + t(15.5, 7, '3D', 6, C.blue, 800),
  'dwl.place.hinged': hinged(),
  opening: doorway(),
  'dwl.place.cased-opening': doorway(),
  'sliding-door': sliding(),
  'dwl.place.door-sliding-2': sliding(),
  'dwl.place.door-bypass': sliding(),
  'dwl.place.door-pocket': pocket(),
  'dwl.place.door-bifold-2': bifold(),
  'garage-door': garage(),
  'dwl.place.door-garage-16': garage(),
  'dwl.place.door-fixed': fixedDoor(),
  'dwl.place.door-barn': barn(),
  'dwl.place.door-shower': shower(),
  'dwl.library': hinged() + plus(16, 4, C.blue),
  // Windows
  window: windowPlan(),
  'dwl.place.double-hung': winFront(),
  'bay-window': bay(),
  'dwl.place.window-bay': bay(),
  'dwl.place.window-box': boxWin(),
  'bow-window': bow(),
  'dwl.place.window-bow': bow(),
  'dwl.place.opening-pass-through': passThrough(),
  'dwl.place.window-niche': niche(),
  // Stairs
  stair: stairsPlan('straight'),
  'stair.straight': stairsPlan('straight'),
  'stair-l': stairsPlan('l'),
  'stair-u': stairsPlan('u'),
  'stair-curved': stairsPlan('curve'),
  'stair-winder': stairsPlan('winder'),
  'stair-spiral': stairsPlan('spiral'),
  landing: landing(),
  ramp: ramp(),
  // Roof
  'roofs.build': roofHouse(),
  'roofs.rebuild': roofHouse() + p('M17.5 3.5a3 3 0 1 1-1-2', 'none', C.blue, 1.2),
  'roofs.autoRebuild': roofHouse() + c(16, 4, 3.4, C.blue, C.paper, 0.8) + t(16, 5.8, 'A', 5, '#fff', 800),
  'roof-plane': roofPlane(),
  skylight: skylight(),
  'roof.hole': roofHole(),
  'roofs.join': joinRoof(),
  'edit-roof-join': joinRoof(),
  dormer: dormer(),
  'roof.floatingDormer': dormer(),
  'roof.gableLine': gableLine(),
  'roof.ceilingPlane': ceilingPlane(),
  'roof.deleteCeilingPlanes': ceilingPlane() + cross(15.5, 15.5),
  'roofs.deleteAuto': deleteRoof(),
  'roofs.defaults': roofHouse() + gear(16, 15.5, 0.7),
  // Framing
  'framing.settings': studFrame(),
  beam: beam(),
  column: post(),
  'framing.plan': framingPlan(),
  'framing.show3d': studFrame() + c(15.5, 15.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 17.3, '3D', 3.6, '#fff', 800),
  'framing.buildAll': studFrame() + c(15.5, 15.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 17.3, 'A', 5, '#fff', 800),
  // Manual framing tools (features/framing/tools.ts)
  'framing-joist': p('M3 3v14M7 3v14M11 3v14M15 3v14', 'none', C.wood, 2) + p('M1.5 3h17M1.5 17h17', 'none', C.woodD, 1.6),
  'framing-rafter': p('M1.5 17L10 3l8.5 14', 'none', C.roof, 1.2) + p('M4 17L10 7.2M16 17L10 7.2', 'none', C.wood, 2) + p('M1.5 17h17', 'none', C.woodD, 1.4),
  'framing-roof-beam': p('M1.5 12L10 3l8.5 9', 'none', C.roof, 1.2) + r(2, 12.5, 16, 4, C.wood, C.line, 0.9) + p('M3.5 14.5h13', 'none', C.woodD, 0.6),
  'framing-blocking': p('M3 2v16M10 2v16M17 2v16', 'none', C.wood, 2) + r(3.8, 7, 5.4, 2.6, C.woodD, C.line, 0.6) + r(10.8, 10.4, 5.4, 2.6, C.woodD, C.line, 0.6),
  'framing-general': r(2, 8, 16, 4, C.wood, C.line, 0.9) + p('M4 10h12', 'none', C.woodD, 0.6) + c(15.5, 15.5, 3.2, C.blue, C.paper, 0.8) + t(15.5, 17.2, 'G', 4.5, '#fff', 800),
  'framing-bearing-line': p('M3 5v9M7 3v11M11 5v9M15 8v9', 'none', C.wood, 1.3) + l(2, 18, 18, 2, C.blue, 1.8, '4 1.6 1.2 1.6'),
  'framing-joist-direction': p('M2 4h16M2 16h16', 'none', C.wood, 1.6) + l(4.5, 10, 15.5, 10, C.blue, 1.3) + p('M2.5 10l3-2.4v4.8zM17.5 10l-3-2.4v4.8z', C.blue, C.blue, 0.6),
  'framing-roof-truss': p('M1.5 15L10 4l8.5 11z', 'none', C.woodD, 1.4) + p('M10 4v11M6 15l2-6.5M14 15l-2-6.5', 'none', C.wood, 1.1),
  'framing-floor-truss': r(1.5, 6, 17, 8, 'none', C.woodD, 1.3) + p('M1.5 6l3.5 8l3.5-8l3.5 8l3.5-8l3 8', 'none', C.wood, 1.1),
  'framing-girder-truss': p('M1.5 14L10 4l8.5 10z', 'none', C.woodD, 1.4) + p('M1.5 16.5h17', 'none', C.woodD, 1.4) + p('M10 4v10M6 14l2-6M14 14l-2-6', 'none', C.wood, 1.1) + c(16, 4.5, 3.2, C.blue, C.paper, 0.8) + t(16, 6.2, '2', 4.5, '#fff', 800),
  'framing-ref-marker': c(10, 10, 4.5, C.blueL, C.blue, 1.1) + p('M10 2v16M2 10h16', 'none', C.blue, 0.9) + t(15.5, 5.5, 'R', 4.5, C.blue, 800),
  // Electrical
  outlet: outlet(),
  'outlet-gfci': outlet() + c(15.5, 15.5, 3.6, C.green, C.paper, 0.8) + t(15.5, 17.3, 'G', 4.8, '#fff', 800),
  'outlet-220': r(3, 2, 14, 16, C.paper, C.line, 1, 2) + c(10, 10, 5, C.greyL, C.line, 0.8) + p('M10 6.6l3.1 5.4H6.9z', C.line, C.line, 0.6),
  switch: switchPlate(),
  light: light(),
  'add-light': c(9, 10, 3, C.yellow, C.orange, 0.9) + p('M9 3v2.4M9 14.6V17M2 10h2.4M13.6 10H16M4 5l1.7 1.7M12.3 13.3L14 15M14 5l-1.7 1.7M5.7 13.3L4 15', 'none', C.orange, 1) + plus(15.5, 15.5),
  wire: wire(),
  'electrical.autoOutlets': autoOutlets(),
  'electrical.autoLights': autoLights(),
  'electrical.deleteWiring': wire() + cross(15.5, 15.5),
  'electrical.schedule': elecSchedule(),
  // Plumbing and HVAC (OURS)
  pipe: pipe(),
  'plumbing.draw.cold': pipe(C.blue),
  'plumbing.draw.hot': pipe(C.red),
  'plumbing.draw.drain': pipe(C.soft),
  'plumbing.draw.vent': pipe(C.green),
  'plumbing.draw.gas': pipe(C.yellow),
  duct: duct(),
  'hvac.draw.supply-duct': duct(C.blueL),
  'hvac.draw.return-duct': duct('#f4c7bf'),
  'hvac.draw.flex-duct': flexDuct(),
  'plumbing.connect': connect(),
  'plumbing.removeAuto': pipe() + cross(15.5, 4.5),
  'plumbing.schedule': r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + c(14, 12, 3, C.blueL, C.blue, 0.8),
  'hvac.schedule': r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + r(11, 10, 6, 4, C.grey, C.line, 0.7),
  'plumbing.show3d': pipe() + c(15.5, 4.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 6.2, '3D', 3.6, '#fff', 800),
  'hvac.show3d': duct() + c(15.5, 4.5, 3.5, C.blue, C.paper, 0.8) + t(15.5, 6.2, '3D', 3.6, '#fff', 800),
  'mep.xray': pipe() + duct().replace(/<rect/g, '<rect opacity=".55"'),
  // Dimensions
  'dim-manual': dimLine(9) + t(10, 7.4, '12', 5, C.line, 700),
  'dim-end-to-end': endToEnd(),
  'dim.p2p': dimLine(9) + c(2, 9, 1.6, C.red, C.line, 0.6) + c(18, 9, 1.6, C.red, C.line, 0.6),
  'dim-interior': interiorDim(),
  'dim-angular': angular(),
  'dim-tape': tape(),
  'annotate.autoExterior': autoExt(),
  'annotate.autoInterior': autoInt(),
  'annotate.deleteAutoDims': dimLine(9) + cross(15.5, 15.5),
  'annotate.deleteAllDims': dimLine(9) + cross(15.5, 15.5),
  'annotate.tempDims': dimLine(9).replace(/stroke="var\(--ic-blue,#2a78d6\)"/, 'stroke="var(--ic-blue,#2a78d6)" stroke-dasharray="2 1.2"'),
  'annotate.dimDefaults': dimLine(7) + gear(15.5, 15.5, 0.7),
  // Text
  text: textA(),
  'text.rich': richText(),
  callout: callout(),
  label: marker(),
  arrow: textArrow(),
  'north-arrow': north(),
  'revision-cloud': cloud(),
  // CAD
  'cad-line': cadLine(),
  'cad-polyline': polyline(),
  'cad-arc': arc(),
  'cad-rect': cadRect(),
  'cad-circle': cadCircle(),
  'cad.box': cadBox(),
  // Dimension, text and CAD tools and edits added with the annotations feature
  'dim-point-to-point': dimLine(9) + c(2, 9, 1.6, C.red, C.line, 0.6) + c(18, 9, 1.6, C.red, C.line, 0.6),
  'dim-baseline': p('M3 3v15', 'none', C.line, 1.2) + l(3, 7, 9, 7, C.blue, 1) + l(3, 11.5, 13, 11.5, C.blue, 1) + l(3, 16, 17, 16, C.blue, 1) + p('M9 5v4M13 9.5v4M17 14v4', 'none', C.line, 1),
  'dim-running': l(2, 12, 18, 12, C.blue, 1) + c(3.2, 12, 1.7, C.paper, C.blue, 1) + p('M8.5 8v8M13.5 8v8M18 8v8', 'none', C.line, 1) + t(8.5, 6.4, '4', 4.5, C.line, 800) + t(13.5, 6.4, '9', 4.5, C.line, 800),
  'dim-centerline': dimLine(15) + l(10, 2, 10, 18, C.blue, 1, '3 1.5 1 1.5') + p('M15 3.8a2.3 2.3 0 1 0 0 3.6', 'none', C.blue, 0.9),
  'rich-text': richText(),
  'leader-line': p('M2.5 17.5L8 9h9', 'none', C.line, 1.1) + p('M2 18l.8-3.2l2 1.5z', C.line, C.line, 0.6) + t(13, 7, 'Ab', 6, C.line, 800),
  marker: c(7, 10, 4.5, C.paper, C.line, 1) + p('M7 5.5a4.5 4.5 0 0 1 4.5 4.5H7z', C.line, 'none', 0) + p('M7 14.5a4.5 4.5 0 0 1-4.5-4.5H7z', C.line, 'none', 0) + l(11.5, 10, 19, 10, C.line, 1) + t(15.5, 8, 'EL', 4, C.blue, 800),
  note: p('M3 10l3-5.5h8l3 5.5l-3 5.5H6z', C.paper, C.line, 1) + t(10, 12.6, '3', 7, C.blue, 800),
  'note-schedule': r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + l(6.5, 6.5, 6.5, 17, C.soft, 0.6) + t(4.3, 9.4, '1', 3.5, C.blue, 800) + t(4.3, 12.9, '2', 3.5, C.blue, 800),
  'edit.findReplace': c(8, 8, 5.5, C.glass, C.line, 1.2) + l(12, 12, 17.5, 17.5, C.line, 2.2) + t(8, 10.4, 'A', 6.5, C.blue, 800),
  'cad-line-arrow': p('M3 17L15 5', 'none', C.line, 1.2) + p('M16.5 3.5l-6 1.6l4.4 4.4z', C.line, C.line, 0.8),
  'cad-construction': l(1.5, 18, 18.5, 2, C.blue, 1, '3 1.5') + c(6, 13.8, 1.5, C.blue, 'none', 0) + c(14, 6.2, 1.5, C.blue, 'none', 0),
  'cad-box': cadBox(),
  'cad-circle-center': cadCircle(),
  'cad-ellipse': p('M2 10a8 5 0 1 0 16 0a8 5 0 1 0 -16 0', 'none', C.line, 1.3) + c(10, 10, 1, C.blue, 'none', 0),
  'cad-oval': r(2, 5, 16, 10, 'none', C.line, 1.3, 5),
  'cad-spline': p('M2 15C5 3 8 3 10 10s5 7 8-5', 'none', C.line, 1.3) + r(1, 14, 2, 2, C.blue, 'none', 0) + r(9, 9, 2, 2, C.blue, 'none', 0) + r(17, 4, 2, 2, C.blue, 'none', 0),
  'cad-point': p('M6 6l8 8M14 6l-8 8', 'none', C.red, 1.6),
  'cad-point-marker': p('M5 5l10 10M15 5L5 15', 'none', C.line, 1.3) + c(10, 10, 2.2, C.paper, C.blue, 1),
  'cad.fillet': p('M3 17V10a7 7 0 0 1 7-7h7', 'none', C.line, 1.4) + p('M3 17V3h14', 'none', C.soft, 0.7) + c(10, 10, 1, C.blue, 'none', 0),
  'cad.chamfer': p('M3 17V8l5-5h9', 'none', C.line, 1.4) + p('M3 8V3h5', 'none', C.soft, 0.7),
  'cad.join': p('M3 17V3h14', 'none', C.line, 1.4) + c(3, 3, 1.8, C.blue, 'none', 0),
  'cad.trim': l(11, 2, 11, 18, C.red, 1.4) + l(2, 10, 11, 10, C.line, 1.3) + l(11, 10, 18, 10, C.soft, 1, '2 1.5'),
  'cad.extend': l(17, 2, 17, 18, C.red, 1.4) + l(2, 10, 9, 10, C.line, 1.3) + l(9, 10, 17, 10, C.blue, 1, '2 1.5'),
  'cad.offset': p('M2 15l5-8h11', 'none', C.line, 1.3) + p('M2 19l5-8h11', 'none', C.blue, 1) + arrow(15, 14, 'down', C.blue, 0.6),
  'cad.changeLineArc': l(2, 16, 18, 16, C.line, 1.2) + p('M2 11A9 9 0 0 1 18 11', 'none', C.blue, 1.2),
  'annotate.editTextInPlace': textA() + pencil(9, 19),
  'annotate.editExtensions': dimLine(12) + r(1, 4, 2, 2, C.paper, C.blue, 0.8) + r(17, 4, 2, 2, C.paper, C.blue, 0.8),
  'annotate.addText': dimLine(12) + t(10, 9.5, '+T', 6, C.blue, 800),
  'annotate.markCenterline': l(10, 2, 10, 18, C.line, 1, '3 1.5 1 1.5') + p('M15 6a3 3 0 1 0 0 4.6', 'none', C.blue, 1.1) + l(14, 4.5, 14, 11.5, C.blue, 1),
  'annotate.autoRoomDims': autoInt(),
  'annotate.noteTypes': p('M2 10l3-5.5h7l3 5.5l-3 5.5H5z', C.paper, C.line, 1) + gear(15, 15, 0.7),
  'annotate.textMacros': r(2, 4, 13, 12, C.paper, C.line, 1) + t(8.5, 12.5, '%', 8, C.blue, 800) + gear(15, 15, 0.7),
  'cad.inputArc': p('M3 16A9 9 0 0 1 17 16', 'none', C.line, 1.3) + c(10, 16, 1, C.blue, 'none', 0) + l(10, 16, 4.6, 10.2, C.blue, 0.8, '1.4 1') + t(15.5, 7, '#', 6, C.blue, 800),
  'cad.arcMode.free': p('M3 15C4 6 15 5 17 14', 'none', C.line, 1.3) + c(3, 15, 1.4, C.blue, 'none', 0) + c(17, 14, 1.4, C.blue, 'none', 0),
  'cad.arcMode.center': p('M17 10A7 7 0 0 1 10 17', 'none', C.line, 1.3) + c(10, 10, 1.3, C.red, 'none', 0) + l(10, 10, 17, 10, C.blue, 0.8, '1.4 1'),
  'cad.arcMode.startEndOn': p('M3 15A8 8 0 0 1 17 15', 'none', C.line, 1.3) + c(3, 15, 1.4, C.blue, 'none', 0) + c(17, 15, 1.4, C.blue, 'none', 0) + c(10, 7.6, 1.4, C.red, 'none', 0),
  'cad.arcMode.tangent': p('M3 15C3 8 9 4 17 5', 'none', C.line, 1.3) + l(3, 17, 3, 6, C.blue, 0.8, '1.4 1') + c(3, 15, 1.4, C.blue, 'none', 0),
  'cad.arcMode.about': p('M16 6A8 8 0 0 1 16 15', 'none', C.line, 1.3) + c(9, 10.5, 1.3, C.red, 'none', 0) + l(9, 10.5, 16, 6, C.blue, 0.8, '1.4 1') + l(9, 10.5, 16, 15, C.blue, 0.8, '1.4 1'),
  'cad.makeBlock': r(2, 2, 16, 16, 'none', C.blue, 1) + l(4.5, 14, 10, 5, C.line, 1.2) + c(13, 12, 3, 'none', C.line, 1.2),
  'cad.explodeBlock': l(3, 15, 8, 7, C.line, 1.2) + c(14, 13, 3, 'none', C.line, 1.2) + p('M2 2h4M2 2v4M18 2h-4M18 2v4M2 18h4M2 18v-4M18 18h-4M18 18v-4', 'none', C.blue, 1),
  'cad.blockManagement': r(2, 3, 12, 14, C.paper, C.line, 1) + l(4, 7, 12, 7, C.soft, 0.8) + l(4, 10.5, 12, 10.5, C.soft, 0.8) + l(4, 14, 12, 14, C.soft, 0.8) + gear(15, 15, 0.7),
  'edit-insert-cad-block': r(5, 5, 13, 13, 'none', C.blue, 1) + l(7, 15, 11, 8, C.line, 1.1) + c(14, 13, 2.2, 'none', C.line, 1.1) + p('M1 5h6M4 2v6', 'none', C.green, 1.4),
  'edit-stretch-cad': r(2, 5, 10, 10, 'none', C.blue, 1, 0) + p('M5 10h12', 'none', C.line, 1.3) + arrow(16.5, 10, 'right', C.blue, 0.6),
  'cad.import': r(2, 2, 13, 16, C.paper, C.line, 1) + p('M4.5 14l3-7l3 5l2-3', 'none', C.blue, 1) + arrow(15.5, 13, 'down', C.green, 0.6),
  'cad.exportDxf': r(2, 2, 13, 16, C.paper, C.line, 1) + p('M4.5 14l3-7l3 5l2-3', 'none', C.blue, 1) + arrow(15.5, 13, 'right', C.green, 0.6),
  // Export Drawing > All Floors: stacked floor sheets.
  'cad.exportDxfAll': r(4.5, 1.5, 11, 14, C.paper, C.line, 0.8) + r(2, 4, 11, 14, C.paper, C.line, 1) + p('M4 15l2.5-6l2.5 4l2-2.5', 'none', C.blue, 1) + arrow(15.5, 14, 'right', C.green, 0.6),
  'cad.export3d': r(2, 2, 13, 16, C.paper, C.line, 1) + p('M8.5 5l4 2.2v4.6l-4 2.2l-4-2.2V7.2z', C.blueL, C.line, 0.8) + arrow(15.5, 15, 'right', C.green, 0.6),
  'ifc.import': r(2, 2, 13, 16, C.paper, C.line, 1) + t(8.5, 12, 'IFC', 5, C.blue, 800) + arrow(15.5, 14, 'down', C.green, 0.6),
  'ifc.export': r(2, 2, 13, 16, C.paper, C.line, 1) + t(8.5, 12, 'IFC', 5, C.blue, 800) + arrow(15.5, 14, 'right', C.green, 0.6),
  'chiefPlan.import': r(2, 2, 13, 16, C.paper, C.line, 1) + t(8.5, 12, 'CA', 5.2, C.blue, 800) + arrow(15.5, 14, 'down', C.green, 0.6),
  // Painter
  paint: bucket(),
  'paint-eyedropper': eyedropper(),
  'paint-adjust': r(2, 2, 12, 12, C.wood, C.line, 0.9) + p('M2 6c4 1 8-1 12 0M2 10c4 1 8-1 12 0', 'none', C.paper, 0.8) + gear(15, 15, 0.8),
  // Terrain
  'site-terrain-perimeter': terrainPerimeter(),
  'site.terrainSpec': terrainSpec(),
  'site.buildTerrain': buildTerrain(),
  'site-build-terrain': buildTerrain(),
  'site.deleteTerrain': hill() + cross(15.5, 15.5),
  'site.showContours': hill(),
  'site-elev-point': elevPoint(),
  'site-elev-line': elevLine(),
  'site-hill': hillMod(),
  'site-valley': valleyMod(),
  'site-raised': raisedMod(),
  'site-lowered': loweredMod(),
  'site-flat': flatMod(),
  'site-patio': paved(),
  'site-path': path(),
  'site-driveway': driveway(),
  'site-sidewalk': sidewalk(),
  'site-property-line': propertyLine(),
  'site.propertyBearings': propertyLine(),
  'plants.chooser': tree(),
  'plants.growth': growPlants(),
  'plants.library': tree() + plus(16, 15.5, C.blue),
  // Families (parents)
  'family.elevation': hill(),
  'family.elevationData': elevPoint(),
  'family.terrainModifier': hillMod(),
  'family.terrainFeature': paved(),
  'family.driveway': driveway(),
  'family.sidewalk': sidewalk(),
  'family.plant': tree(),
  'family.floor': p('M2 9l8-3l8 3l-8 3z', C.wood, C.line, 0.9) + p('M2 9v1.6l8 3l8-3V9', C.woodD, C.line, 0.9) + p('M2 13.5l8 3l8-3', 'none', C.line, 0.9) + plus(15.5, 4.5),
  'family.plumbing': pipe(),
  'family.structure': beam(),
};

// Shared with prefix rules in index.ts.
export const MOTIFS = { hinged, winFront, sliding, doorway, niche, baseCab, light, outlet, tree, fence } as const;
