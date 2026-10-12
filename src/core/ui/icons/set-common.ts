// Icons for the Standard, Edit, View, Floor, 3D, Snaps, Layout, side-window
// and Edit Toolbar buttons. Keys are command / tool / edit-tool ids (or
// shared motif names used by the prefix rules in index.ts).

import { arrow, bucket, c, C, cross, gear, house, l, magnifier, minus, overviewHouse, p, plus, r, sheet, slabs, t, videoCam } from './parts';

const undoArrow = (flip: boolean): string => {
  const d = 'M6.5 4.5L2.5 8.5l4 4M3 8.5h8.5a5 5 0 0 1 0 10H8';
  const g = p(d, 'none', C.blue, 2.2);
  return flip ? `<g transform="translate(20 0) scale(-1 1)">${g}</g>` : g;
};

const floppy = (): string =>
  r(2.5, 2.5, 15, 15, C.blue, C.line, 1, 1.5) + r(5.5, 2.5, 9, 5.5, C.paper, C.line, 0.8) + r(11.5, 3.5, 2, 3.5, C.blue, 'none', 0) + r(5, 11, 10, 6.5, C.greyL, C.line, 0.8) + l(6.5, 13.2, 13.5, 13.2, C.soft, 0.7) + l(6.5, 15.2, 13.5, 15.2, C.soft, 0.7);

const folder = (open = true): string =>
  p('M1.5 4.5h5l1.5 1.5h8.5v2.5h-15z', C.orange, C.line, 0.9) +
  (open ? p('M1.5 16.5l2.5-8h14.5l-2.5 8z', C.yellow, C.line, 1) + p('M1.5 6v10.5', 'none', C.line, 1) : r(1.5, 7, 15, 9.5, C.yellow, C.line, 1));

const clipboard = (): string => r(3.5, 3.5, 12, 15, C.wood, C.line, 1, 1) + r(6.5, 2, 6, 3.5, C.grey, C.line, 0.9, 1) + r(5.5, 6.5, 8, 10, C.paper, C.line, 0.8) + l(7, 9, 12, 9, C.soft, 0.7) + l(7, 11, 12, 11, C.soft, 0.7) + l(7, 13, 11, 13, C.soft, 0.7);

const twoSheets = (): string => sheet(2, 1.5, 10, 13) + sheet(8, 5.5, 10, 13) + l(10, 11, 15, 11, C.soft, 0.7) + l(10, 13, 15, 13, C.soft, 0.7) + l(10, 15, 14, 15, C.soft, 0.7);

const scissors = (): string =>
  p('M5 2l7.5 11M15 2L7.5 13', 'none', C.soft, 1.6) + c(6, 15.5, 2.8, C.paper, C.red, 1.6) + c(14, 15.5, 2.8, C.paper, C.red, 1.6) + c(10, 7.5, 0.8, C.line, 'none', 0);

const redX = (): string => p('M4.5 4.5l11 11M15.5 4.5l-11 11', 'none', C.red, 3.2);

const printer = (): string =>
  r(5, 2, 10, 6, C.paper, C.line, 0.9) + r(2, 7.5, 16, 7, C.grey, C.line, 1, 1.2) + r(5, 12, 10, 6.5, C.paper, C.line, 0.9) + l(7, 14.5, 13, 14.5, C.soft, 0.7) + l(7, 16.5, 12, 16.5, C.soft, 0.7) + c(15.5, 9.7, 0.8, C.green, 'none', 0);

const marquee = (): string => r(5, 5, 6, 6, 'none', C.red, 0.9).replace('/>', ' stroke-dasharray="1.6 1.2"/>');

const bracketHouse = (): string =>
  p('M2 6V2h4M14 2h4v4M18 14v4h-4M6 18H2v-4', 'none', C.blue, 1.4) + house(5, 15, 1);

const hand = (): string =>
  p(
    'M6.5 18.5c-1.5-1.5-3.5-4-4.2-5.2c-.6-1 .6-2 1.6-1.2l2.1 2V5c0-1.6 2.3-1.6 2.3 0v5.2V3.6c0-1.6 2.3-1.6 2.3 0v6.6V4.6c0-1.6 2.3-1.6 2.3 0v6V6.6c0-1.5 2.2-1.5 2.2 0v6.6c0 2.6-1 4.4-2.2 5.3z',
    C.paper,
    C.line,
    1,
  );

const floorStack = (label: string): string => slabs(6, 11) + t(10, 9.2, label, 6.5, C.paper, 800).replace('stroke="none"', 'stroke="none" paint-order="stroke"');

const sectionArrow = (): string => p('M2 3v15', 'none', C.red, 1.5) + arrow(5.5, 4.5, 'right', C.red, 0.75) + arrow(5.5, 16.5, 'right', C.red, 0.75);

const elevationHouse = (): string =>
  p('M6 18v-8h12v8z', C.paper, C.line, 0.9) + p('M4.8 10.6L12 4.5l7.2 6.1z', C.roof, C.line, 0.9) + r(8, 12, 2.5, 2.5, C.glass, C.line, 0.6) + r(13, 13, 2.6, 5, C.woodD, C.line, 0.6);

const elevLetter = (ch: string): string => elevationHouse() + r(0.5, 1, 7.5, 7.5, C.blue, C.line, 0.6, 1.2) + t(4.25, 7, ch, 6.5, '#fff', 800);

const magnet = (): string =>
  p('M4 3v7a6 6 0 0 0 12 0V3h-3.5v7a2.5 2.5 0 0 1-5 0V3z', C.red, C.line, 1) + r(4, 3, 3.5, 2.5, C.greyL, C.line, 0.8) + r(12.5, 3, 3.5, 2.5, C.greyL, C.line, 0.8);

const protractor = (): string =>
  p('M2 16a8 8 0 0 1 16 0z', C.yellow, C.line, 1) + p('M10 16L15.7 10.3', 'none', C.red, 1.4) + p('M4.5 16a5.5 5.5 0 0 1 11 0', 'none', C.woodD, 0.6) + c(10, 16, 1, C.line, 'none', 0);

const dotGrid = (): string => {
  let s = r(1.5, 1.5, 17, 17, C.paper, C.soft, 0.8);
  for (let x = 4; x <= 16; x += 4) for (let y = 4; y <= 16; y += 4) s += c(x, y, 0.7, C.soft, 'none', 0);
  return s + c(12, 8, 2, C.blue, C.line, 0.8);
};

const books = (): string =>
  r(2, 3, 3.2, 15, C.red, C.line, 0.8) + r(5.2, 2, 3.2, 16, C.blue, C.line, 0.8) + r(8.4, 4, 3, 14, C.green, C.line, 0.8) + p('M12.5 18v-6.5h4.5V18M12.5 14h4.5M13 11.5v-4.5h3.5v4.5', C.wood, C.line, 0.9);

const tree = (): string =>
  r(1.5, 2, 6, 4, C.yellow, C.line, 0.8) + p('M4.5 6v10h4M4.5 10h4', 'none', C.soft, 0.9) + r(8.5, 8, 9, 4, C.yellow, C.line, 0.8) + sheet(8.5, 13.5, 6.5, 5.5) + l(10, 16.5, 13, 16.5, C.blue, 0.8);

const layerStack = (): string =>
  p('M10 3l8 3.5l-8 3.5l-8-3.5z', C.blueL, C.line, 0.9) + p('M2 10l8 3.5l8-3.5', 'none', C.line, 0.9) + p('M2 13.5l8 3.5l8-3.5', 'none', C.line, 0.9) + p('M5.5 6.5c1.5-1.4 2.8-2 4.5-2s3 .6 4.5 2c-1.5 1.4-2.8 2-4.5 2s-3-.6-4.5-2z', C.paper, C.line, 0.7) + c(10, 6.5, 1.2, C.line, 'none', 0);

const propsSheet = (): string => sheet(3.5, 1.5, 13, 17) + [6, 9, 12, 15].map((y) => r(5.5, y - 0.8, 2, 1.6, C.blue, 'none', 0) + l(9, y, 14, y, C.soft, 0.8)).join('');

const pageArrow = (dir: 'up' | 'down'): string => sheet(3, 1.5, 11, 15) + arrow(14, dir === 'up' ? 11 : 13, dir, C.blue, 0.85);

const sendToLayout = (): string => r(5.5, 2.5, 13, 15, C.paper, C.line, 1) + r(13.5, 12.5, 5, 5, C.greyL, C.line, 0.8) + arrow(6, 9, 'right', C.green, 0.9);

const camOrbit = (): string => videoCam(4, 7).replace(/<circle cx="(\d+(\.\d+)?)" cy="(\d+(\.\d+)?)" r="2"/g, '<circle cx="$1" cy="$3" r="1.6"') + p('M2 15a8.5 5 0 0 0 16 0', 'none', C.blue, 1.4) + arrow(17.5, 13.5, 'up', C.blue, 0.6);

const pictureFrame = (): string => r(1.5, 3, 17, 14, C.paper, C.line, 1) + p('M3 15l4.5-5l3 3l2.5-2.5l4 4.5z', C.green, C.line, 0.7) + c(13.5, 7, 1.8, C.yellow, C.orange, 0.7);

const technique = (fill: string, roof: string, line: string = C.line, dash = ''): string =>
  p('M3 11v7h14v-7', fill, line, 1).replace('/>', dash ? ` stroke-dasharray="${dash}"/>` : '/>') +
  p('M1.5 11.5L10 4l8.5 7.5z', roof, line, 1).replace('/>', dash ? ` stroke-dasharray="${dash}"/>` : '/>') +
  r(8.5, 13.5, 3, 4.5, line === C.line ? C.woodD : 'none', line, 0.6);

const recordDot = (): string => videoCam(2, 6) + c(16, 15, 3.4, C.red, C.paper, 0.9);
const stopSquare = (): string => videoCam(2, 6) + r(12.5, 11.5, 6.5, 6.5, C.line, C.paper, 0.9, 1);
const playTri = (): string => videoCam(2, 6) + c(15.5, 14.5, 4, C.green, C.paper, 0.9) + p('M14.2 12.6l3.4 1.9l-3.4 1.9z', '#fff', 'none', 0);

// ---- Edit Toolbar motifs

const arrowCursor = (fill: string = C.paper): string => p('M4 2v13.5l3.4-3.2l2.6 6l2.4-1.1l-2.6-5.8h4.7z', fill, C.line, 1);
const openObject = (): string => r(2.5, 2.5, 15, 15, C.paper, C.line, 1, 1) + r(2.5, 2.5, 15, 3.5, C.blue, C.line, 1, 1) + l(5, 9, 15, 9, C.soft, 0.8) + l(5, 11.5, 15, 11.5, C.soft, 0.8) + r(11, 13.5, 4.5, 2.5, C.blueL, C.line, 0.7);
const copyPaste = (): string => twoSheets() + r(11.5, 11.5, 7, 7, C.green, C.line, 0.7, 1.5) + p('M13 15h4M15 13v4', 'none', '#fff', 1.3);
const transform = (): string => r(2, 9, 8, 8, C.blueL, C.line, 0.9) + r(9, 2, 8, 8, C.paper, C.line, 0.9).replace('/>', ' stroke-dasharray="1.6 1.2"/>') + p('M6 7.5c0-3 2-5 5-5', 'none', C.red, 1.2) + arrow(11, 2.5, 'right', C.red, 0.5);
const multipleCopy = (): string => r(1.5, 1.5, 7, 7, C.blueL, C.line, 0.9) + r(6.5, 6.5, 7, 7, C.blueL, C.line, 0.9) + r(11.5, 11.5, 7, 7, C.blueL, C.line, 0.9);
const p2p = (): string => c(4, 15, 2.2, C.green, C.line, 0.9) + c(16, 5, 2.2, C.red, C.line, 0.9) + l(5.6, 13.4, 14.4, 6.6, C.line, 1, '2 1.5') + p('M11.5 5.5l3.2 1.1l-1 3.2', 'none', C.blue, 1.2);
const center = (): string => r(1.5, 13, 17, 4, C.greyL, C.line, 0.9) + r(6.5, 5, 7, 7, C.wood, C.line, 0.9) + l(10, 1.5, 10, 18.5, C.red, 0.9, '2 1.2') + p('M2.5 8.5h3M17.5 8.5h-3', 'none', C.blue, 1.2) + p('M4 7l1.5 1.5L4 10M16 7l-1.5 1.5L16 10', 'none', C.blue, 1.1);
const reflect = (): string => l(10, 1.5, 10, 18.5, C.red, 1, '2 1.2') + p('M8 4L2 15h6z', C.blueL, C.line, 0.9) + p('M12 4l6 11h-6z', C.paper, C.line, 0.9).replace('/>', ' stroke-dasharray="1.6 1.2"/>');
const parallel = (): string => l(2, 16, 18, 16, C.line, 1.6) + l(4, 6, 16, 6, C.blue, 1.6) + p('M7 8.5v5M13 8.5v5', 'none', C.red, 1) + arrow(10, 11, 'down', C.red, 0.5);
const layerProps = (): string => layerStack() + gear(15, 15, 0.8);
const align = (): string => l(3, 2, 3, 18, C.red, 1.4) + r(3.5, 4, 12, 4, C.blueL, C.line, 0.9) + r(3.5, 11, 8, 4, C.wood, C.line, 0.9);
const selectNext = (): string => r(2.5, 5.5, 9, 9, C.greyL, C.line, 0.9) + r(6.5, 2.5, 9, 9, C.blueL, C.line, 0.9) + arrow(15.5, 15, 'right', C.blue, 0.8);
const addBreak = (): string => wallH() + p('M10 2v16', 'none', C.red, 1.5) + p('M8 4.5l2-2.5l2 2.5M8 15.5l2 2.5l2-2.5', 'none', C.red, 1.1);
const wallH = (): string => r(1.5, 7, 17, 6, C.greyL, C.line, 1);
const reverseLayers = (): string => r(1.5, 4, 17, 3, C.brick, C.line, 0.8) + r(1.5, 7, 17, 4, C.wood, C.line, 0.8) + r(1.5, 11, 17, 2.5, C.paper, C.line, 0.8) + p('M15 14.5v3.5M15 18l-1.5-1.5M15 18l1.5-1.5M5 18v-3.5M5 14.5l-1.5 1.5M5 14.5l1.5 1.5', 'none', C.blue, 1.1);
const hingeFlip = (): string => r(0.5, 14, 4, 4, C.greyL, C.line, 0.8) + r(15.5, 14, 4, 4, C.greyL, C.line, 0.8) + r(4.5, 5, 1.6, 9, C.wood, C.line, 0.8) + p('M6 5a9 9 0 0 1 8.5 9', 'none', C.blue, 0.8) + p('M7 2.5h7M14 2.5l-1.6-1.4M14 2.5l-1.6 1.4', 'none', C.red, 1.1);
const swingFlip = (): string => r(0.5, 8, 4, 4, C.greyL, C.line, 0.8) + r(15.5, 8, 4, 4, C.greyL, C.line, 0.8) + r(4.5, 1.5, 1.6, 6.5, C.wood, C.line, 0.8) + p('M6 1.5a6.5 6.5 0 0 1 6.5 6.5', 'none', C.blue, 0.8) + p('M6 18.5a6.5 6.5 0 0 0 6.5-6.5', 'none', C.blue, 0.8).replace('/>', ' stroke-dasharray="1.5 1.2"/>') + p('M17 13v5M17 18l-1.4-1.6M17 18l1.4-1.6', 'none', C.red, 1.1);
const ceilingIcon = (shape: string): string => p('M2 18V9h16v9', C.paper, C.line, 0.9) + p(shape, C.blueL, C.line, 1);
const tray = (): string => p('M2 17V6h16v11', C.paper, C.line, 0.9) + p('M2 6h16v3h-3v2.5H5V9H2z', C.blueL, C.line, 0.9);
const nestedTray = (): string => p('M2 17V5h16v12', C.paper, C.line, 0.9) + p('M2 5h16v2.5h-2.5V10h-2.5v2H6.5v-2H4V7.5H2z', C.blueL, C.line, 0.9);
const calcMaterials = (): string => r(3, 1.5, 14, 17, C.grey, C.line, 1, 1.5) + r(5, 3.5, 10, 4, C.greenL, C.line, 0.7) + [9.5, 12.5, 15.5].map((y) => [5.5, 9, 12.5].map((x) => r(x, y, 2.2, 2, C.paper, C.line, 0.5)).join('')).join('');
const moldingReset = (): string => p('M2 3h16v3H5v11H2z', C.wood, C.line, 0.9) + p('M2 6h3', 'none', C.woodD, 0.8) + p('M15.5 10a4 4 0 1 1-1.2-2.8', 'none', C.blue, 1.3) + p('M14.6 5.5v2.2h2.2', 'none', C.blue, 1.3);
const cadToWalls = (): string => p('M2 16L10 4l8 12', 'none', C.line, 0.9) + c(2, 16, 1, C.paper, C.line, 0.6) + c(10, 4, 1, C.paper, C.line, 0.6) + c(18, 16, 1, C.paper, C.line, 0.6) + r(4, 15, 12, 3.5, C.greyL, C.line, 0.9) + arrow(10, 11.5, 'down', C.blue, 0.55);
const openView = (): string => videoCam(1.5, 6) + r(11, 10.5, 8, 7.5, C.paper, C.line, 0.8) + house(12.5, 17, 0.5);

export const COMMON_ICONS: Record<string, string> = {
  // Standard
  'file.new': sheet() + house(6.5, 15.5, 0.65, C.paper, C.blue),
  'file.open': folder(),
  'file.save': floppy(),
  'file.saveAs': floppy() + p('M11 18l1-3.5l5.5-5.5l2.5 2.5l-5.5 5.5z', C.yellow, C.line, 0.8),
  'file.sample': sheet() + house(6.5, 15.5, 0.65),
  'layout.print': printer(),
  // Edit
  'edit.undo': undoArrow(false),
  'edit.redo': undoArrow(true),
  'edit.cut': scissors(),
  'edit.copy': twoSheets(),
  'edit.paste': clipboard(),
  'edit.pasteHold': clipboard() + c(15.5, 15.5, 3, C.blue, C.paper, 0.8) + c(15.5, 15.5, 0.9, '#fff', 'none', 0),
  'edit.duplicate': twoSheets() + plus(),
  'edit.copyPasteInPlace': twoSheets() + c(15.5, 15.5, 3, C.blue, C.paper, 0.8) + c(15.5, 15.5, 0.9, '#fff', 'none', 0),
  'edit.pasteHoldPosition': clipboard() + c(15.5, 15.5, 3, C.blue, C.paper, 0.8) + c(15.5, 15.5, 0.9, '#fff', 'none', 0),
  'paste-mode': clipboard(),
  'edit.delete': redX(),
  'edit.selectAll': r(2, 2, 16, 16, C.blueL, C.blue, 1).replace('/>', ' stroke-dasharray="2 1.4"/>') + arrowCursor(),
  'edit.selectObjects': arrowCursor(),
  'edit.prefs': gear(10, 10, 1.9),
  'edit.defaults': sheet() + gear(13.5, 13.5, 1.05),
  // View / zoom
  'window.zoom': magnifier(8, 8, 5.5, marquee()),
  'window-zoom': magnifier(8, 8, 5.5, marquee()),
  'window.zoomIn': magnifier(8, 8, 5.5, p('M5.2 8h5.6M8 5.2v5.6', 'none', C.line, 1.6)),
  'window.zoomOut': magnifier(8, 8, 5.5, p('M5.2 8h5.6', 'none', C.line, 1.6)),
  'window.undoZoom': magnifier(8, 8, 5.5, p('M10.5 9.5A2.8 2.8 0 1 0 6.2 6', 'none', C.blue, 1.3) + p('M5.3 4.6l.9 1.6l1.7-.6', 'none', C.blue, 1.3)),
  'view.fit': r(1.5, 3.5, 17, 13, C.paper, C.line, 1) + p('M4 6l3 2.5M16 6l-3 2.5M4 14l3-2.5M16 14l-3-2.5', 'none', C.blue, 1.2) + p('M4 6h2.2M4 6v2M16 6h-2.2M16 6v2M4 14h2.2M4 14v-2M16 14h-2.2M16 14v-2', 'none', C.blue, 1.2),
  'window.fillBuilding': bracketHouse(),
  // Menu-only commands (menus branch): Fill Window variants, View toggles, File and Tools items
  'window.fillWindow': r(1.5, 3.5, 17, 13, C.paper, C.line, 1) + p('M4 6l3 2.5M16 6l-3 2.5M4 14l3-2.5M16 14l-3-2.5', 'none', C.blue, 1.2) + p('M4 6h2.2M4 6v2M16 6h-2.2M16 6v2M4 14h2.2M4 14v-2M16 14h-2.2M16 14v-2', 'none', C.blue, 1.2),
  'window.fillSelected': r(1.5, 3.5, 17, 13, C.paper, C.line, 1) + r(7, 7.5, 6, 5, C.blueL, C.blue, 1) + p('M4 6l2.5 2M16 6l-2.5 2M4 14l2.5-2M16 14l-2.5-2', 'none', C.blue, 1.1),
  'view.rebuild3d': p('M10 2.5l7 4v7l-7 4l-7-4v-7z', C.blueL, C.line, 1) + p('M3 6.5l7 4l7-4M10 10.5v7', 'none', C.line, 0.9) + p('M15.5 13.5a4 4 0 1 1-1.2-2.9', 'none', C.green, 1.5),
  // Appearance branch: View > Color and View > Crosshairs
  'view.color': c(7, 8, 4.5, C.red, C.line, 0.8) + c(13, 8, 4.5, C.green, C.line, 0.8) + c(10, 13, 4.5, C.blue, C.line, 0.8),
  'view.crosshairs': l(10, 1.5, 10, 18.5, C.line, 1.2) + l(1.5, 10, 18.5, 10, C.line, 1.2) + c(10, 10, 3, 'none', C.red, 1.2),
  'view.statusBar': r(1.5, 3, 17, 14, C.paper, C.line, 1) + r(1.5, 13.5, 17, 3.5, C.greyL, C.line, 0.8) + l(3.5, 15.25, 9, 15.25, C.blue, 1.2),
  'view.toolbars': r(1.5, 3, 17, 14, C.paper, C.line, 1) + r(1.5, 3, 17, 4, C.greyL, C.line, 0.8) + [3.5, 6.5, 9.5].map((x) => r(x, 4, 2, 2, C.blue, 'none', 0)).join(''),
  'file.info': c(10, 10, 8, C.blue, C.line, 1) + t(10, 14.5, 'i', 12, '#fff', 800),
  'file.clearRecent': folder() + redX(),
  'tools.captureView': r(1.5, 5, 17, 12, C.greyL, C.line, 1, 1.5) + r(6.5, 3, 7, 3, C.grey, C.line, 0.8) + c(10, 11, 3.6, C.blueL, C.line, 1) + c(10, 11, 1.6, C.blue, 'none', 0),
  'view.frame3d': bracketHouse(),
  'window.pan': hand(),
  'window-pan': hand(),
  'view.refresh': p('M15.5 6.5A6.5 6.5 0 1 0 16.5 12', 'none', C.green, 2) + p('M16.5 2.5v4.5H12', 'none', C.green, 2),
  'view.grid': dotGrid(),
  // Coordinate System Indicator (X red, Y green) and the Child Tool Palette
  'view.axesFloating': l(4, 16, 17, 16, C.red, 1.6) + l(4, 16, 4, 3, C.green, 1.6) + p('M17 16l-3-1.8v3.6z', C.red, 'none', 0) + p('M4 3l-1.8 3h3.6z', C.green, 'none', 0),
  'view.axesFixed': r(2, 2, 16, 16, C.paper, C.soft, 0.8) + l(6, 14, 16, 14, C.red, 1.5) + l(6, 14, 6, 4, C.green, 1.5),
  'view.axesOrigin': l(10, 3, 10, 17, C.blue, 1.4) + l(3, 10, 17, 10, C.blue, 1.4) + c(10, 10, 2.2, C.paper, C.blue, 1),
  'view.toolPalette': r(1.5, 2, 7, 16, C.greyL, C.line, 0.9) + [4, 8, 12].map((y) => r(3, y, 4, 3, C.blue, 'none', 0)).join('') + r(10, 2, 8.5, 16, C.paper, C.line, 0.9),
  'view.levelsAbove': slabs(6, 11) + arrow(16, 4.5, 'up', C.green, 0.7),
  'view.plan': r(1.5, 1.5, 17, 17, C.paper, C.line, 1) + p('M1.5 10h8v8.5M9.5 10V1.5M9.5 6h9', 'none', C.line, 1.6),
  'view.split': r(1.5, 2.5, 17, 15, C.paper, C.line, 1) + l(10, 2.5, 10, 17.5, C.line, 1.2) + p('M3 6h5v8H3z', 'none', C.soft, 0.8) + house(11.5, 14.5, 0.6),
  'view.layout': r(1.5, 3, 17, 14, C.paper, C.line, 1) + r(3, 4.5, 9, 11, C.greyL, C.line, 0.7) + r(13, 4.5, 4, 11, C.blueL, C.line, 0.7),
  'view.tabSelect': r(1.5, 4, 17, 13, C.paper, C.line, 1) + r(1.5, 2, 7, 3, C.blue, C.line, 0.8) + r(8.5, 2, 6, 3, C.greyL, C.line, 0.8),
  'view.toolbarConfig': r(1.5, 3, 17, 4, C.greyL, C.line, 0.8) + r(1.5, 9, 17, 4, C.greyL, C.line, 0.8) + [3, 6, 9, 12].map((x) => r(x, 3.8, 2.2, 2.4, C.blue, 'none', 0) + r(x, 9.8, 2.2, 2.4, C.green, 'none', 0)).join('') + gear(15, 15.5, 0.75),
  // Floors
  'levels.down': slabs(5, 10) + arrow(10, 15.5, 'down', C.blue, 0.8),
  'levels.up': slabs(9, 14) + arrow(10, 4.5, 'up', C.blue, 0.8),
  'levels.change': floorStack('1'),
  'levels.addAbove': slabs(8, 13) + plus(15.5, 4.5),
  'levels.addBelow': slabs(4, 9) + plus(15.5, 15.5),
  'levels.delete': slabs(6, 11) + cross(15.5, 15.5),
  'levels.settings': slabs(5, 10) + gear(15, 15, 0.8),
  'tools.referenceDisplay': p('M4 3h13v11H4z', C.greyL, C.grey, 0.9).replace('/>', ' stroke-dasharray="1.6 1"/>') + p('M2 6h13v11H2z', C.paper, C.line, 1) + p('M2 11h7v6M9 6v5', 'none', C.line, 1.4),
  'levels.reference': p('M4 3h13v11H4z', C.greyL, C.grey, 0.9).replace('/>', ' stroke-dasharray="1.6 1"/>') + p('M2 6h13v11H2z', C.paper, C.line, 1) + p('M2 11h7v6M9 6v5', 'none', C.line, 1.4),
  // Edit > Find/Replace Text: a magnified "A"
  'edit.findReplace': magnifier(8, 8, 5.5, t(8, 10.6, 'A', 7, C.line, 700)),
  // Build > Floor > Rebuild Walls/Floors/Ceilings: floor slabs with a refresh arrow
  'build.rebuild': slabs(9, 14) + p('M14 2.5a3.5 3.5 0 1 1-2.6 1.2', 'none', C.blue, 1.3) + p('M10.6 2.2l.9 1.6l1.6-.8', 'none', C.blue, 1.2),
  // View > Line Weights: three lines of growing weight
  'view.lineWeights': l(3, 5, 17, 5, C.line, 0.8) + l(3, 10, 17, 10, C.line, 1.8) + l(3, 15.5, 17, 15.5, C.line, 3),
  // Edit > Delete Objects: a few objects and a red X
  'edit.deleteObjects': r(2, 2.5, 6, 5, C.paper, C.line, 0.9) + c(5, 13.5, 3, C.paper, C.line, 0.9) + r(10, 4, 7, 4, C.greyL, C.line, 0.9) + p('M11 12l6 6M17 12l-6 6', 'none', C.red, 2),
  'foundation.build': p('M2 9h16v4H2z', C.concrete, C.line, 0.9) + p('M0.8 13h18.4v4.5H0.8z', C.concrete, C.line, 0.9) + p('M4 10.5h1M8 11.5h1M12 10.5h1M15 11.5h1M3 15h1M7 16h1M11 15h1M16 16h1', 'none', C.soft, 1) + plus(15.5, 4.5),
  'foundation.delete': p('M2 9h16v4H2z', C.concrete, C.line, 0.9) + p('M0.8 13h18.4v4.5H0.8z', C.concrete, C.line, 0.9) + cross(15.5, 4.5),
  'foundation.auto': p('M2 9h16v4H2z', C.concrete, C.line, 0.9) + p('M0.8 13h18.4v4.5H0.8z', C.concrete, C.line, 0.9) + p('M14 2.5a3.5 3.5 0 1 1-2.6 1.2', 'none', C.blue, 1.2),
  'foundation.select': p('M2 9h16v4H2z', C.concrete, C.line, 0.9) + p('M0.8 13h18.4v4.5H0.8z', C.concrete, C.line, 0.9) + `<g transform="translate(9 -1) scale(.55)">${arrowCursor()}</g>`,
  // 3D: cameras and overviews
  camera: videoCam(2, 4) + p('M8 11.5l-4 7M8 11.5l4 7M8 11.5v7', 'none', C.line, 1),
  'view.walk': videoCam(2, 4) + p('M8 11.5l-4 7M8 11.5l4 7M8 11.5v7', 'none', C.line, 1) + c(16, 15.5, 3.3, C.green, C.paper, 0.8) + p('M14.8 13.8l2.6 1.7l-2.6 1.7z', '#fff', 'none', 0),
  'view.3d': overviewHouse(),
  'cameras.perspectiveOverview': overviewHouse(),
  'cameras.floorOverview': overviewHouse(false),
  'framing.overview': overviewHouse(true, true),
  'framing.overview2': overviewHouse(true, true) + r(13.5, 1, 6, 5, C.blue, C.line, 0.6, 1) + t(16.5, 5, 'O', 4.5, '#fff', 800),
  'cameras.orthoOverview': p('M3 8v8h14V8', C.paper, C.line, 0.9) + p('M3 8l2.5-5h9L17 8z', C.roof, C.line, 0.9) + r(8.5, 11, 3, 5, C.woodD, 'none', 0) + p('M3 8h14', 'none', C.line, 0.9),
  'cameras.isometric': p('M10 2l7 4v8l-7 4l-7-4V6z', C.paper, C.line, 0.9) + p('M3 6l7 4l7-4M10 10v8', 'none', C.line, 0.9) + p('M3 6l7-4l7 4l-7 4z', C.roof, C.line, 0.9),
  section: elevationHouse() + sectionArrow(),
  'section.backClipped': elevationHouse() + sectionArrow() + l(19, 3, 19, 18, C.red, 1, '1.5 1'),
  'section-back-clipped': elevationHouse() + sectionArrow() + l(19, 3, 19, 18, C.red, 1, '1.5 1'),
  'cameras.orthoFloorOverview':
    p('M3 7v9h14V7z', C.paper, C.line, 0.9) + l(3, 7, 5.5, 4, C.line, 0.7, '1.2 1') + l(5.5, 4, 14.5, 4, C.line, 0.7, '1.2 1') + l(14.5, 4, 17, 7, C.line, 0.7, '1.2 1') + p('M10 7v9M3 11.5h7', 'none', C.line, 0.7),
  'wall-elevation': r(1.5, 5, 17, 12, C.paper, C.line, 1) + r(4, 8, 4, 5, C.glass, C.line, 0.7) + r(11, 8, 4, 9, C.wood, C.line, 0.7) + arrow(10, 2.6, 'down', C.red, 0.55),
  'cameras.elevationFront': elevLetter('F'),
  'cameras.elevationBack': elevLetter('B'),
  'cameras.elevationLeft': elevLetter('L'),
  'cameras.elevationRight': elevLetter('R'),
  'cameras.elevationAll': elevationHouse() + r(0.5, 1, 7.5, 7.5, C.green, C.line, 0.6, 1.2) + t(4.25, 7, 'A', 6.5, '#fff', 800),
  'cameras.save': videoCam(2, 4) + r(11.5, 11.5, 7, 7, C.blue, C.line, 0.8, 1) + r(13, 11.5, 4, 2.5, C.paper, 'none', 0),
  'view.saveActive': videoCam(2, 4) + r(11.5, 11.5, 7, 7, C.green, C.line, 0.8, 1) + r(13, 11.5, 4, 2.5, C.paper, 'none', 0),
  'view.editActive': videoCam(2, 4) + r(11, 10.5, 7.5, 8, C.paper, C.line, 0.8, 1) + l(12.5, 13, 17, 13, C.soft, 0.7) + l(12.5, 15.5, 17, 15.5, C.soft, 0.7),
  'cameras.panel': tree(),
  'cameras.exitView': videoCam(2, 5) + cross(15.5, 15.5),
  'cameras.recordStart': recordDot(),
  'cameras.recordStop': stopSquare(),
  'cameras.playPath': playTri(),
  'cameras.stopPlayback': stopSquare(),
  'cameras.turntable': videoCam(4, 3) + p('M2 15a8 3.5 0 0 0 16 0a8 3.5 0 0 0-16 0', 'none', C.blue, 1.2) + arrow(17, 13.5, 'up', C.blue, 0.5),
  'cameras.panorama': p('M1.5 6c5-2 12-2 17 0v9c-5-2-12-2-17 0z', C.glass, C.line, 1) + p('M3 13.5l3.5-4l3 2.5l2.5-2l4.5 3.5', 'none', C.green, 1.1) + t(10, 8.5, '360', 4.5, C.blue, 800),
  'cameras.vr': p('M2 7.5h16v6.5h-5.5l-1.5-2.5h-2L7.5 14H2z', C.grey, C.line, 1) + c(6, 10.5, 2, C.glass, C.line, 0.7) + c(14, 10.5, 2, C.glass, C.line, 0.7),
  'walk-path': p('M3 16c3-8 6 2 9-6s4-4 5-6', 'none', C.blue, 1.4).replace('/>', ' stroke-dasharray="2 1.4"/>') + c(3, 16, 1.6, C.green, C.line, 0.7) + videoCam(10, 1).replace(/<(rect|path|circle)/g, '<$1 transform="scale(.6) translate(8 2)"'),
  // Layout
  'layout.addPlan': sendToLayout(),
  'layout.add3d': sendToLayout(),
  'layout.addSchedule': sendToLayout(),
  'layout.sendToLayout': sendToLayout(),
  'layout.open': r(1.5, 2.5, 17, 15, C.paper, C.line, 1) + r(3, 4, 9.5, 12, C.greyL, C.line, 0.7) + r(13.5, 4, 3.5, 12, C.blueL, C.line, 0.7),
  'layout.prevSheet': pageArrow('up'),
  'layout.nextSheet': pageArrow('down'),
  'layout.newSheet': sheet(3, 1.5, 11, 15) + plus(),
  'layout.duplicateSheet': twoSheets() + plus(),
  'layout.deleteSheet': sheet(3, 1.5, 11, 15) + cross(),
  'layout.titleBlock': sheet(3, 1.5, 13, 17) + r(8.5, 13, 6.5, 4.5, C.blueL, C.line, 0.7),
  'layout.refresh3d': sheet(3, 1.5, 11, 15) + p('M17.5 12.5a3.6 3.6 0 1 1-1-2.6', 'none', C.green, 1.4) + p('M17 7.6v2.6h-2.6', 'none', C.green, 1.4),
  'layout.renumber': sheet(3, 1.5, 11, 15) + t(8.5, 13, '1 2', 5.5, C.blue, 800),
  'layout.defaultSheets': twoSheets() + gear(15, 15, 0.75),
  'layout.exportPlanPdf': sheet() + r(1.5, 10, 11, 6, C.red, C.line, 0.7, 1) + t(7, 14.6, 'PDF', 4.8, '#fff', 800),
  'layout.exportSheetsPdf': sheet() + r(1.5, 10, 11, 6, C.red, C.line, 0.7, 1) + t(7, 14.6, 'PDF', 4.8, '#fff', 800),
  'layout.exportSheetPdf': sheet() + r(1.5, 10, 11, 6, C.red, C.line, 0.7, 1) + t(7, 14.6, 'PDF', 4.8, '#fff', 800),
  // Snaps
  'tools.objectSnaps': magnet() + r(13.5, 14, 4, 4, C.blue, C.line, 0.8),
  'tools.angleSnaps': protractor(),
  'tools.gridSnaps': dotGrid(),
  'tools.toolSearch': magnifier(8, 8, 5.5),
  // Side windows
  'interior.library': books(),
  'materials.library': books(),
  'cameras.projectBrowser': tree(),
  'panel.layers': layerStack(),
  'panel.properties': propsSheet(),
  'panel.cameras': tree(),
  'panel.library': books(),
  // 3D view navigation
  'view3d.orbit': camOrbit(),
  'view3d.pan': hand(),
  'view3d.centerOnPoint': videoCam(1, 3) + c(14.5, 14.5, 4, 'none', C.red, 1.2) + p('M14.5 9v3M14.5 17v3M9 14.5h3M17 14.5h3', 'none', C.red, 1.1),
  'view3d.focus': videoCam(1, 3) + r(10, 10, 8.5, 8.5, C.wood, C.line, 0.8) + p('M9 9h3M9 9v3M19.5 9h-3M19.5 9v3M9 19.5h3M9 19.5v-3M19.5 19.5h-3M19.5 19.5v-3', 'none', C.blue, 1.1),
  'view3d.dolly': videoCam(2, 6) + arrow(16.5, 9.5, 'right', C.blue, 0.75) + p('M2 17h16', 'none', C.soft, 0.8),
  'view3d.tilt': `<g transform="rotate(-18 10 10)">${videoCam(2, 6)}</g>` + p('M16 3a6 6 0 0 1 0 8', 'none', C.blue, 1.3) + arrow(16, 13, 'down', C.blue, 0.45),
  'export.picture': pictureFrame(),
  'cad.export3dImage': pictureFrame(),
  'rendering.saveImage': pictureFrame(),
  'cad.exportPlanImage': pictureFrame(),
  // Rendering techniques
  'rendering.technique.standard': technique(C.paper, C.roof),
  'rendering.technique.lines': technique('none', 'none'),
  'rendering.technique.pbr': technique(C.yellow, C.orange) + p('M17 2l.7 1.8l1.8.7l-1.8.7L17 7l-.7-1.8l-1.8-.7l1.8-.7z', C.yellow, C.orange, 0.5),
  'rendering.raytrace': technique(C.yellow, C.orange) + p('M17 2l.7 1.8l1.8.7l-1.8.7L17 7l-.7-1.8l-1.8-.7l1.8-.7z', C.yellow, C.orange, 0.5),
  'rendering.technique.clay': technique('#f1efe9', '#e2ded4', C.soft),
  'rendering.technique.glass': technique(C.glass, C.blueL, C.blue),
  'rendering.technique.technical': technique('none', 'none', C.blue, '') + p('M3 14.5h14M6 11v7M14 11v7', 'none', C.blue, 0.5),
  'rendering.technique.watercolor': technique('#f7e3c5', '#e7a28f', C.soft) + c(15.5, 4, 2.4, C.blueL, 'none', 0),
  'rendering.options': technique(C.paper, C.roof) + gear(15.5, 15.5, 0.75),
  'rendering.ao': technique(C.paper, C.roof) + p('M3 17.5h14', 'none', C.soft, 2),
  'rendering.bloom': c(10, 10, 4, C.yellow, C.orange, 1) + p('M10 1.5v3M10 15.5v3M1.5 10h3M15.5 10h3M4 4l2 2M14 14l2 2M4 16l2-2M14 6l2-2', 'none', C.orange, 1.2),
  'rendering.sun.settings': c(10, 10, 4, C.yellow, C.orange, 1) + p('M10 1.5v3M10 15.5v3M1.5 10h3M15.5 10h3M4 4l2 2M14 14l2 2M4 16l2-2M14 6l2-2', 'none', C.orange, 1.2),
  'rendering.sun.study': c(7, 7, 3.4, C.yellow, C.orange, 1) + p('M2 17l5-4l4 2.5l7-6', 'none', C.blue, 1.2) + c(18, 9.5, 1, C.blue, 'none', 0),
  'rendering.sun.now': c(8, 8, 3.4, C.yellow, C.orange, 1) + c(14, 14, 4.5, C.paper, C.line, 1) + p('M14 11.5V14h2', 'none', C.line, 1.1),
  'rendering.sun.sky': p('M1.5 3h17v14h-17z', C.blueL, C.line, 0.9) + p('M4 9a3 2 0 0 1 5-1a2.4 2 0 0 1 4 1.6H4z', C.paper, 'none', 0) + p('M1.5 14h17v3h-17z', C.greenL, C.line, 0.8),
  'rendering.sun.images': pictureFrame() + c(15.5, 6, 2.3, C.yellow, C.orange, 0.7),
  'rendering.sun.nightLights': p('M13.5 3a7 7 0 1 0 3.5 12.5a5.5 5.5 0 0 1-3.5-12.5z', '#4b5a8c', C.line, 0.9) + c(6, 12, 2.4, C.yellow, C.orange, 0.8),
  // Rendering feature: more techniques, Camera View Options, Lighting and the Sun Angle tool.
  'rendering.technique.handdrawn': technique('none', 'none', C.line, '2.2 1.1') + p('M1.8 11.2l16.4 .8M2.6 18.4l14.8-.6', 'none', C.soft, 0.6),
  'rendering.technique.duotone': technique('#ecd9b6', '#8a6440', '#4a3424'),
  'rendering.technique.next': technique(C.paper, C.roof) + arrow(15.5, 15.5, 'right', C.blue, 0.65),
  'rendering.technique.prev': technique(C.paper, C.roof) + arrow(4.5, 15.5, 'left', C.blue, 0.65),
  'rendering.handDrawnOnTop': technique(C.paper, C.roof) + p('M1.5 16.5c2-1.2 4-1.2 6 0s4 1.2 6 0s3.2-1 5-.2', 'none', C.line, 1.1),
  'rendering.sun.toggle': c(10, 10, 4, C.yellow, C.orange, 1) + p('M10 1.5v3M10 15.5v3M1.5 10h3M15.5 10h3', 'none', C.orange, 1.2) + p('M3 17L17 3', 'none', C.red, 1.6),
  'rendering.sun.move': c(7, 7, 3.6, C.yellow, C.orange, 1) + p('M7 1.8v1.4M1.8 7h1.4M3.3 3.3l1 1', 'none', C.orange, 1) + p('M14.5 10.5v8M10.5 14.5h8', 'none', C.blue, 1.2) + arrow(14.5, 10.5, 'up', C.blue, 0.45) + arrow(18.5, 14.5, 'right', C.blue, 0.45),
  'rendering.moon.move': p('M8.5 2.5a5 5 0 1 0 3.5 8.5a4 4 0 0 1-3.5-8.5z', '#c9d4ee', '#4a5d8c', 0.9) + p('M14.5 10.5v8M10.5 14.5h8', 'none', C.blue, 1.2) + arrow(14.5, 10.5, 'up', C.blue, 0.45) + arrow(18.5, 14.5, 'right', C.blue, 0.45),
  'rendering.sun.dateTime': c(6.5, 6.5, 3.2, C.yellow, C.orange, 1) + r(8.5, 8.5, 10, 9.5, C.paper, C.line, 0.9) + r(8.5, 8.5, 10, 2.5, C.red, C.line, 0.9) + l(10.5, 13.5, 16.5, 13.5, C.soft, 0.7) + l(10.5, 15.8, 14.5, 15.8, C.soft, 0.7),
  'rendering.slider': technique(C.paper, C.roof) + r(11, 7, 8, 12, '#30343b', 'none', 0) + p('M11 1.5v17', 'none', C.red, 1.5),
  'rendering.depthCue': technique(C.paper, C.roof) + r(9, 2, 10, 17, 'rgba(255,255,255,0.72)', 'none', 0) + p('M9 2v17', 'none', C.soft, 0.6),
  'rendering.denoise': technique(C.yellow, C.orange) + p('M15.5 1.5l.7 1.8l1.8.7l-1.8.7l-.7 1.8l-.7-1.8l-1.8-.7l1.8-.7z', C.paper, C.blue, 0.6),
  'rendering.backdrop': r(1.5, 3, 17, 14, C.blueL, C.line, 1) + p('M1.5 15l5-6l4 4l3-3l5 5v2h-17z', C.green, C.line, 0.7) + c(14, 7, 1.8, C.yellow, C.orange, 0.7),
  'rendering.backdrop.rotate': c(10, 10, 7, C.blueL, C.line, 1) + p('M3 10h14M10 3c-3 3.5-3 10.5 0 14M10 3c3 3.5 3 10.5 0 14', 'none', C.line, 0.7) + p('M4 15.5a8 3 0 0 0 12 0', 'none', C.red, 1.3) + arrow(16, 15.5, 'right', C.red, 0.45),
  'rendering.importBackdrop': pictureFrame() + arrow(15.5, 14.5, 'down', C.blue, 0.6),
  'rendering.reflections': r(4, 2, 12, 16, C.glass, C.line, 1, 1) + p('M6 7l4-3M6 12l8-6M9 15l5-4', 'none', C.paper, 1.2) + p('M2 18.5h16', 'none', C.soft, 0.8),
  'view3d.shadows': p('M1.5 17.5h17', 'none', C.soft, 1) + p('M4 17.5v-6l4-3.5l4 3.5v6z', C.paper, C.line, 0.9) + p('M12 17.5v-6l6 6z', 'rgba(0,0,0,0.35)', 'none', 0) + c(15.5, 4.5, 2.4, C.yellow, C.orange, 0.8),
  'view3d.hideFacingWalls': p('M3 11v7h14v-7', C.paper, C.line, 1).replace('/>', ' stroke-dasharray="1.8 1.2"/>') + p('M1.5 11.5L10 4l8.5 7.5z', C.roof, C.line, 1) + r(5, 12.5, 4, 5.5, C.wood, C.line, 0.6) + r(11, 12.5, 4, 3, C.glass, C.line, 0.6) + p('M2 2l16 16', 'none', C.red, 1.2),
  'sun-angle': c(5.5, 14.5, 2.6, C.yellow, C.orange, 0.9) + p('M5.5 9.6v1.4M5.5 18v1M.8 14.5h1.4M2.2 11.2l1 1M8 17l.9.9', 'none', C.orange, 0.9) + p('M8.5 11.5L16.5 3.5', 'none', C.line, 1.4) + p('M17.6 2.4l-1.2 4.4l-3.2-3.2z', C.line, C.line, 0.6),
  // Sun Angle edit tools: a hatched plan shadow beside a small house, with the sun (Make) or a red cross (Delete).
  'sunangle.makeShadow': p('M7 18.5l4-6h7.5l-4 6z', C.greyL, C.soft, 0.8) + p('M9 17.5l2.6-4M11.6 18l3-4.5M14.2 18l2.6-4', 'none', C.soft, 0.6) + r(2.5, 11, 6, 7.5, C.paper, C.line, 0.9) + p('M1.5 11.5l4-3.5l4 3.5z', C.roof, C.line, 0.9) + c(15, 4.5, 2.6, C.yellow, C.orange, 0.9),
  'sunangle.deleteShadow': p('M7 18.5l4-6h7.5l-4 6z', C.greyL, C.soft, 0.8) + p('M9 17.5l2.6-4M11.6 18l3-4.5M14.2 18l2.6-4', 'none', C.soft, 0.6) + r(2.5, 11, 6, 7.5, C.paper, C.line, 0.9) + p('M1.5 11.5l4-3.5l4 3.5z', C.roof, C.line, 0.9) + p('M12 2l6 6M18 2l-6 6', 'none', C.red, 1.6),
  'electrical.interiorLights': c(10, 8, 5, C.yellow, C.orange, 1) + r(7.5, 13, 5, 4, C.grey, C.line, 0.8) + l(8, 18.5, 12, 18.5, C.line, 1),
  'electrical.lightsOn': c(10, 8, 5, C.yellow, C.orange, 1) + r(7.5, 13, 5, 4, C.grey, C.line, 0.8) + p('M2 3l2 2M18 3l-2 2M1 9h2M17 9h2', 'none', C.orange, 1.1),
  'electrical.lightsOff': c(10, 8, 5, C.greyL, C.soft, 1) + r(7.5, 13, 5, 4, C.grey, C.line, 0.8),
  // Material painter scopes (Edit Toolbar while painting)
  'materials.scope.component': bucket() + r(13, 1.5, 6, 6, C.blue, C.line, 0.6),
  'materials.scope.object': bucket() + r(13, 1.5, 6, 6, C.wood, C.line, 0.6),
  'materials.scope.room': bucket() + p('M13 7.5V1.5h6v6z', C.greenL, C.line, 0.6),
  'materials.scope.floor': bucket() + p('M12.5 4l3.2-2.3L19 4l-3.3 2.3z', C.wood, C.line, 0.6),
  'materials.scope.plan': bucket() + overviewHouse().replace(/<path/g, '<path transform="translate(12.5 0) scale(.35)"'),
  'materials.match': bucket() + c(16, 4, 3, C.green, C.paper, 0.8) + p('M14.6 4l1 1l1.9-2', 'none', '#fff', 1.1),
  // Edit Toolbar common tools
  'edit.selectNext': selectNext(),
  'edit.openObject': openObject(),
  'edit.copyPaste': copyPaste(),
  'edit.transform': transform(),
  'edit.multipleCopy': multipleCopy(),
  'edit.parallel': parallel(),
  'edit.p2pMove': p2p(),
  'edit.center': center(),
  'edit.reflect': reflect(),
  'edit.layerProps': layerProps(),
  'edit.align': align(),
  'edit.alignLeft': align(),
  'edit.alignRight': `<g transform="translate(20 0) scale(-1 1)">${align()}</g>`,
  'edit.alignTop': `<g transform="rotate(90 10 10) translate(0 20) scale(1 -1)">${align()}</g>`,
  'edit.alignBottom': `<g transform="rotate(-90 10 10)">${align()}</g>`,
  'edit.alignCenterH': l(10, 2, 10, 18, C.red, 1.2, '2 1.2') + r(3, 4, 14, 4, C.blueL, C.line, 0.9) + r(5.5, 11, 9, 4, C.wood, C.line, 0.9),
  'edit.alignCenterV': l(2, 10, 18, 10, C.red, 1.2, '2 1.2') + r(4, 3, 4, 14, C.blueL, C.line, 0.9) + r(11, 5.5, 4, 9, C.wood, C.line, 0.9),
  'edit.distributeH': r(1.5, 6, 4, 8, C.blueL, C.line, 0.8) + r(8, 6, 4, 8, C.blueL, C.line, 0.8) + r(14.5, 6, 4, 8, C.blueL, C.line, 0.8) + p('M5.5 16.5h2.5M12 16.5h2.5', 'none', C.red, 1.1),
  'edit.distributeV': r(6, 1.5, 8, 4, C.blueL, C.line, 0.8) + r(6, 8, 8, 4, C.blueL, C.line, 0.8) + r(6, 14.5, 8, 4, C.blueL, C.line, 0.8) + p('M16.5 5.5V8M16.5 12v2.5', 'none', C.red, 1.1),
  'edit.rotate90': r(4, 9, 9, 9, C.blueL, C.line, 0.9) + p('M6 6.5a7 7 0 0 1 10 3', 'none', C.red, 1.3) + arrow(16, 11, 'down', C.red, 0.5),
  'edit.addBreak': addBreak(),
  'wallTypes.reverseLayers': reverseLayers(),
  'openings.flipHinge': hingeFlip(),
  'openings.flipSwing': swingFlip(),
  'ceilings.flat': ceilingIcon('M2 9h16v2.5H2z'),
  'ceilings.vaulted': ceilingIcon('M2 9l8-6l8 6v1.6l-8-5.4l-8 5.4z'),
  'ceilings.cathedral': ceilingIcon('M2 9l8-7l8 7v2l-8-7l-8 7z'),
  'ceilings.tray': tray(),
  'ceilings.coffered': nestedTray(),
  'ceilings.none': p('M2 18V9h16v9', C.paper, C.line, 0.9) + p('M2 9h16', 'none', C.line, 1) + cross(15, 5),
  'ceilings.menu': ceilingIcon('M2 9h16v2.5H2z'),
  'estimating.room': calcMaterials(),
  'estimating.selection': calcMaterials(),
  'estimating.all': calcMaterials(),
  'estimating.floor': calcMaterials(),
  'estimating.prices': r(2, 2, 16, 16, C.paper, C.line, 1) + t(10, 14, '$', 11, C.green, 800),
  'estimating.export': calcMaterials() + arrow(16, 15, 'right', C.green, 0.6),
  'estimating.settings': calcMaterials() + gear(15.5, 15.5, 0.7),
  'moldings.resetSelected': moldingReset(),
  'moldings.editSelected': p('M2 3h16v3H5v11H2z', C.wood, C.line, 0.9) + gear(14, 13, 0.85),
  'moldings.defaults': p('M2 3h16v3H5v11H2z', C.wood, C.line, 0.9) + gear(14, 13, 0.85),
  'moldings.report': sheet() + p('M6 9h7v2H8v5H6z', C.wood, C.line, 0.6),
  'cad.toWalls': cadToWalls(),
  'camera.openView': openView(),
  'edit.setDefault': sheet() + c(13.5, 13.5, 4, C.blue, C.paper, 0.8) + p('M11.6 13.5l1.4 1.4l2.6-2.8', 'none', '#fff', 1.3),
  'edit.addToLibrary': books() + plus(15.5, 5),
  'edit.objectLayer': layerProps(),
  // Misc commands
  'help.keys': r(1.5, 5, 17, 10, C.paper, C.line, 1, 1.5) + [3.5, 6.5, 9.5, 12.5].map((x) => r(x, 7, 2, 2, C.greyL, C.line, 0.6)).join('') + r(5, 11, 10, 2, C.greyL, C.line, 0.6) + r(15, 7, 2, 2, C.greyL, C.line, 0.6),
  'help.about': c(10, 10, 8, C.blue, C.line, 1) + t(10, 14.5, 'i', 12, '#fff', 800),
  'help.launch': c(10, 10, 8, C.blue, C.line, 1) + t(10, 14.5, '?', 12, '#fff', 800),
  'license.activate': p('M3 13a4 4 0 1 1 5.5-3.7L18 9.3v3h-2v2h-2.5v-2H8.5A4 4 0 0 1 3 13z', C.yellow, C.line, 0.9) + c(4.8, 9.3, 1.2, C.paper, C.line, 0.6),
  'license.purchase': p('M1.5 3.5h3l2 9h9.5l2-6.5H5.5', 'none', C.line, 1.2) + p('M6 6h11.5l-1.6 5H7.2z', C.blueL, C.line, 0.7) + c(8, 16, 1.5, C.paper, C.line, 0.9) + c(15, 16, 1.5, C.paper, C.line, 0.9),
  'templates.new': sheet() + r(5.5, 8, 6, 6, C.blueL, C.line, 0.7).replace('/>', ' stroke-dasharray="1.4 1"/>'),
  'templates.save': floppy(),
  'templates.saveDefaults': floppy() + gear(15.5, 15.5, 0.7),
  'templates.importDefaults': folder() + gear(15.5, 15.5, 0.7),
  'templates.resetDefaults': gear(10, 10, 1.6) + p('M16 15.5a3 3 0 1 1-.9-2.1', 'none', C.blue, 1.2),
  'schedules.open': r(2, 3, 16, 14, C.paper, C.line, 1) + l(2, 6.5, 18, 6.5, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + l(8, 3, 8, 17, C.soft, 0.6) + r(2, 3, 16, 3.5, C.blueL, C.line, 0.9),
  'rooms.areaSummary': r(2, 2, 16, 16, C.greenL, C.line, 1) + t(10, 13.5, 'ft²', 7, C.line, 800),
  'rooms.autoName': r(2, 2, 16, 16, C.paper, C.line, 1) + t(10, 12, 'Aa', 7.5, C.blue, 800) + p('M5 15h10', 'none', C.soft, 0.8),
  // Material painter (also used by the tool ids in set-build)
  'materials.planMaterials': r(2, 2, 7, 7, C.brick, C.line, 0.8) + r(11, 2, 7, 7, C.wood, C.line, 0.8) + r(2, 11, 7, 7, C.blueL, C.line, 0.8) + r(11, 11, 7, 7, C.greenL, C.line, 0.8),
  'materials.new': r(2, 2, 13, 13, C.brick, C.line, 0.9) + p('M2 6.3h13M2 10.6h13M6 2v4.3M11 6.3v4.3M6 10.6V15', 'none', C.paper, 0.8) + plus(15.5, 15.5),
  'materials.edit': r(2, 2, 13, 13, C.wood, C.line, 0.9) + p('M2 6c4 1 8-1 13 0M2 10c4 1 8-1 13 0', 'none', C.woodD, 0.8) + gear(15, 15, 0.75),
  'materials.import': pictureFrame() + arrow(15.5, 15.5, 'down', C.green, 0.55),
  'materials.replace': r(1.5, 1.5, 8, 8, C.brick, C.line, 0.8) + r(10.5, 10.5, 8, 8, C.wood, C.line, 0.8) + p('M11 4.5h4.5v3.5M9 15.5H4.5V12', 'none', C.blue, 1.2),
  'materials.purgeTextures': pictureFrame() + cross(15.5, 15.5),
  minus: minus(10, 10),
};
