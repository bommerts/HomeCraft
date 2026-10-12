// The Materials List columns [M p.1377]: Chief's names, how they show and
// whether they can be edited for each kind of row. Shared by the list view,
// the Specification dialog and the exports. Pure, no DOM.

import type { RowKind } from './costing';
import type { ColumnId } from './types';

export type CellType = 'text' | 'number' | 'money' | 'percent';

export interface ColumnDef {
  id: ColumnId;
  /** Chief's column name. */
  label: string;
  /** What the column holds (Specification dialog). */
  hint: string;
  type: CellType;
  /** <col> class (width). */
  cls: string;
  /** Narrowest width on screen, px (the table scrolls sideways below the sum). */
  minWidth: number;
  /** Spreadsheet width in characters. */
  width: number;
  /** Row kinds whose cell can be edited. */
  edit: RowKind[];
  /** Editor: free text / number, or a drop-down. */
  editor?: 'category' | 'unit' | 'floor';
}

const ALL: RowKind[] = ['live', 'manual', 'report'];
const TYPED: RowKind[] = ['manual', 'report'];

export const COLUMNS: Record<ColumnId, ColumnDef> = {
  category: { id: 'category', label: 'Category', hint: 'Materials List category', type: 'text', cls: 'c-cat', minWidth: 120, width: 14, edit: ALL, editor: 'category' },
  subcategory: { id: 'subcategory', label: 'Sub Category', hint: 'Your subcategory (the estimator’s own category by default)', type: 'text', cls: 'c-sub', minWidth: 100, width: 14, edit: ALL },
  floor: { id: 'floor', label: 'Floor', hint: 'Floor the item is on', type: 'text', cls: 'c-floor', minWidth: 90, width: 10, edit: TYPED, editor: 'floor' },
  label: { id: 'label', label: 'Label', hint: 'Label shown in plan view', type: 'text', cls: 'c-label', minWidth: 100, width: 12, edit: ALL },
  supplier: { id: 'supplier', label: 'Supplier', hint: 'Who supplies the item', type: 'text', cls: 'c-supplier', minWidth: 120, width: 14, edit: ALL },
  manufacturer: { id: 'manufacturer', label: 'Manufacturer', hint: 'Manufacturer of the item', type: 'text', cls: 'c-supplier', minWidth: 120, width: 14, edit: ALL },
  code: { id: 'code', label: 'Code', hint: 'Code or SKU', type: 'text', cls: 'c-code', minWidth: 140, width: 22, edit: ALL },
  size: { id: 'size', label: 'Size', hint: 'Size description', type: 'text', cls: 'c-size', minWidth: 100, width: 10, edit: ALL },
  item: { id: 'item', label: 'Description', hint: 'What the item is', type: 'text', cls: 'c-item', minWidth: 220, width: 34, edit: ALL },
  qty: { id: 'qty', label: 'Count', hint: 'Calculated quantity', type: 'number', cls: 'c-qty', minWidth: 72, width: 9, edit: TYPED },
  extra: { id: 'extra', label: 'Extra', hint: 'Additional quantity (waste)', type: 'number', cls: 'c-extra', minWidth: 72, width: 8, edit: ALL },
  unit: { id: 'unit', label: 'Units', hint: 'Unit of the Count and Extra', type: 'text', cls: 'c-unit', minWidth: 52, width: 5, edit: TYPED, editor: 'unit' },
  unitCost: { id: 'unitCost', label: 'Price', hint: 'Price per unit', type: 'money', cls: 'c-money', minWidth: 92, width: 10, edit: ALL },
  markup: { id: 'markup', label: '% Markup', hint: 'Markup percentage', type: 'percent', cls: 'c-pct', minWidth: 74, width: 8, edit: ALL },
  labor: { id: 'labor', label: 'Labor', hint: 'Labor cost per unit', type: 'money', cls: 'c-money', minWidth: 92, width: 10, edit: ALL },
  equipment: { id: 'equipment', label: 'Equipment', hint: 'Equipment cost per unit', type: 'money', cls: 'c-money', minWidth: 92, width: 10, edit: ALL },
  total: { id: 'total', label: 'Total', hint: '(Count + Extra) × Price × (1 + % Markup) + (Count + Extra) × (Labor + Equipment)', type: 'money', cls: 'c-total', minWidth: 108, width: 12, edit: [] },
  notes: { id: 'notes', label: 'Comment', hint: 'Your comment (the calculation notes until you type one)', type: 'text', cls: 'c-notes', minWidth: 180, width: 36, edit: ALL },
};

export const NUMERIC_COLUMNS = new Set<ColumnId>(['qty', 'extra', 'unitCost', 'markup', 'labor', 'equipment', 'total']);
