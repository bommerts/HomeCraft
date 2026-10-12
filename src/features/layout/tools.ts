// The layout's own drawing tools (Tools > Layout > Layout Page Tools and the
// layout toolbar): text, callouts, manual dimensions, lines, arrows, boxes,
// circles, revision clouds and layout tables, all drawn directly on the
// page. In the layout tab the plan's CAD, text and dimension tools map onto
// these (view.ts layoutTakeTool), as in Chief where every CAD tool works on
// layout pages. Icons reuse the plan tools' icons.

import { registerCommand } from '../../core/registry';
import { ICONS } from '../../core/ui/icons';
import { C, c, l, p, r, t } from '../../core/ui/icons/parts';
import { activeLayoutView, type ToolMode } from './view';

const onLayout = (): boolean => !!activeLayoutView();

const TOOLS: [ToolMode, string, string, string][] = [
  ['text', 'Text', 'Click on the page to place a text box.', 'text'],
  ['callout', 'Callout', 'Click on the page to place a detail callout (number over page).', 'callout'],
  ['dim', 'Manual Dimension', 'Click two points to dimension them; over a view the dimension measures at its scale.', 'dim-manual'],
  ['line', 'Draw Line', 'Drag on the page to draw a line.', 'cad-line'],
  ['arrow', 'Draw Arrow', 'Drag on the page to draw a line with an arrowhead at its end.', 'arrow'],
  ['rect', 'Rectangle', 'Drag on the page to draw a box.', 'cad-rect'],
  ['circle', 'Circle / Oval', 'Drag on the page to draw a circle or oval.', 'cad-circle'],
  ['cloud', 'Revision Cloud', 'Drag on the page to draw a revision cloud around a change.', 'revision-cloud'],
  ['pageTable', 'Layout Page Table', 'Click on the page to place a table of the layout pages (sheet index).', ''],
  ['revisionTable', 'Layout Revision Table', 'Click on the page to place a table of this page’s revisions.', ''],
];

const tableIcon = (accent: string): string =>
  r(2, 3, 16, 14, C.paper, C.line, 1) + r(2, 3, 16, 3.5, accent, C.line, 0.9) + l(2, 10, 18, 10, C.soft, 0.6) + l(2, 13.5, 18, 13.5, C.soft, 0.6) + l(7, 3, 7, 17, C.soft, 0.6);

for (const [mode, label, desc, icon] of TOOLS) {
  const id = `layout.draw.${mode}`;
  if (icon && ICONS[icon]) ICONS[id] = ICONS[icon];
  registerCommand({
    id,
    label,
    menu: 'Tools/Layout/Layout Page Tools',
    order: 630,
    description: desc,
    enabled: onLayout,
    checked: () => activeLayoutView()?.tool === mode,
    run: () => {
      const v = activeLayoutView();
      v?.setTool(v.tool === mode ? 'select' : mode);
    },
  });
}
ICONS['layout.draw.pageTable'] = tableIcon(C.blueL) + t(14, 15.8, '#', 5, C.blue, 800);
ICONS['layout.draw.revisionTable'] = tableIcon(C.blueL) + p('M10 9.5l4 6h-8z', C.yellow, C.line, 0.7) + t(10, 14.7, '1', 3.6, C.line, 800);
ICONS['layout.addElevation'] = r(1.5, 4, 17, 13, C.paper, C.line, 1) + p('M4 15V9l6-4 6 4v6z', 'none', C.line, 1) + r(8.5, 11, 3, 4, C.paper, C.line, 0.7) + l(1.5, 15, 18.5, 15, C.line, 1.2);
ICONS['layout.addRevision'] = r(3, 2, 12, 16, C.paper, C.line, 1) + p('M7 7c1.5-2 3.5-2 5 0c1.5 2 3.5 2 5 0', 'none', C.red, 1.1) + t(10, 15, 'REV', 4.2, C.line, 800);
ICONS['layout.masterPage'] = r(2, 3, 12, 15, C.paper, C.line, 1) + r(5, 1.5, 12, 15, C.paper, C.line, 1) + r(5, 12.5, 12, 4, C.blueL, C.line, 0.7) + t(11, 9.6, '0', 6, C.blue, 800);
ICONS['layout.displayOptions'] = ICONS['panel.layers'] ?? r(2, 3, 16, 14, C.paper, C.line, 1);
ICONS['layout.insertBefore'] = ICONS['layout.newSheet'];
ICONS['layout.editTitleBlock'] = ICONS['layout.titleBlock'];
ICONS['file.newLayout'] = ICONS['layout.open'];
ICONS['file.printPreview'] = (ICONS['layout.print'] ?? '') + c(14.5, 13.5, 3.6, C.paper, C.blue, 1.2) + l(17, 16, 19, 18, C.blue, 1.4);
ICONS['file.drawingSheetSetup'] = r(2, 3, 14, 13, C.paper, C.line, 1) + r(4.5, 5.5, 9, 8, 'none', C.blue, 0.8).replace('/>', ' stroke-dasharray="1.6 1.2"/>') + c(15, 15, 3.6, C.greyL, C.line, 0.9) + c(15, 15, 1.2, C.line, 'none', 0);
ICONS['layout.updateLive'] = ICONS['layout.refresh3d'];
ICONS['layout.updatePlotLines'] = ICONS['layout.refresh3d'];
ICONS['view.drawingSheet'] = r(1.5, 3, 17, 14, 'none', C.blue, 1.2) + r(4, 5.5, 12, 9, 'none', C.blue, 0.8).replace('/>', ' stroke-dasharray="1.6 1.2"/>') + c(10, 10, 1.5, C.blue, 'none', 0);

registerCommand({
  id: 'layout.zoomIn',
  label: 'Zoom In (Layout)',
  menu: 'Tools/Layout/Layout Page Tools',
  order: 640,
  enabled: onLayout,
  run: () => activeLayoutView()?.zoomBy(1.25),
});
registerCommand({ id: 'layout.zoomOut', label: 'Zoom Out (Layout)', menu: 'Tools/Layout/Layout Page Tools', order: 641, enabled: onLayout, run: () => activeLayoutView()?.zoomBy(1 / 1.25) });
registerCommand({
  id: 'layout.fitSheet',
  label: 'Fill Window (Layout)',
  menu: 'Tools/Layout/Layout Page Tools',
  order: 642,
  description: 'Fit the page to the window.',
  enabled: onLayout,
  run: () => activeLayoutView()?.fitView(),
});
registerCommand({
  id: 'layout.addImage',
  label: 'Add Picture…',
  menu: 'Tools/Layout/Layout Page Tools',
  order: 614,
  description: 'Add a picture or logo to the page.',
  enabled: onLayout,
  run: () => void activeLayoutView()?.addImage(),
});
