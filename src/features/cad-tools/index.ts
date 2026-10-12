// CAD (Chief X18's CAD menu and CAD parent button): lines, lines with
// arrows, polylines, construction lines, arcs (in the five Arc Creation
// Modes, and Input Arc), rectangular polylines and boxes, circles, ovals,
// ellipses, splines and temporary points on the 'cad' and
// 'cad-construction' layers; object snaps (ends,
// midpoints, centres, quadrants, intersections, perpendicular, on object);
// CAD edit tools (break, join, fillet, chamfer, trim, extend, change
// line/arc, convert, offset); Edit > Stretch CAD; CAD blocks (Make /
// Explode CAD Block, CAD Block Management); Default Settings > CAD.

import { registerLayer, registerToolGroup } from '../../core/registry';
import './data';
import './draw';
import './entity';
import './tools';
import './arcs';
import './stretch';
import './blocks';
import './edit';
import './defaults';

registerLayer({ id: 'cad', name: 'CAD Lines & Shapes', group: 'Annotation', order: 88 });
registerLayer({ id: 'cad-construction', name: 'Construction Lines', group: 'Annotation', order: 89 });
registerToolGroup({ id: 'cad', label: 'CAD', order: 87 });

export { drawShape } from './draw';
export { shapeTitle } from './entity';
