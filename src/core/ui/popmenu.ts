// A small contextual (right-click) menu for the view tabs, side window title
// bars and the browsers' trees. Chief draws every contextual menu the same
// way, so this renders through the plan/3D contextual menu (contextmenu.ts):
// square corners, an icon column, the same rows, colours and keyboard
// handling. Esc, a click elsewhere or a blur closes it.

import { getApp } from '../app';
import { closeContextMenu, isContextMenuOpen, openContextMenu, type MenuEntry } from './contextmenu';

export interface PopItem {
  label: string;
  run?: () => void;
  disabled?: boolean;
  checked?: boolean;
  /** Draw a separator above this item. */
  separator?: boolean;
  /** Right-aligned hint (hotkey). */
  hint?: string;
  /** Icon id (core/ui/icons) or SVG markup. */
  icon?: string;
}

export function closePopMenu(): void {
  closeContextMenu();
}

export function isPopMenuOpen(): boolean {
  return isContextMenuOpen();
}

/** Show a menu at screen point (x, y). */
export function popMenu(x: number, y: number, items: PopItem[]): void {
  const entries: MenuEntry[] = [];
  items.forEach((it, i) => {
    if (it.separator && i > 0) entries.push({ separator: true });
    entries.push({ label: it.label, run: it.run, disabled: it.disabled, checked: it.checked, hotkey: it.hint, icon: it.icon });
  });
  openContextMenu(getApp(), null, { x, y }, 'custom', entries);
}
