// A small contextual (right-click) menu for the view tabs, side window title
// bars and the browsers' trees. It reuses the menu bar's dropdown classes so
// it looks like every other menu. Esc, a click elsewhere or a blur closes it.

export interface PopItem {
  label: string;
  run?: () => void;
  disabled?: boolean;
  checked?: boolean;
  /** Draw a separator above this item. */
  separator?: boolean;
  /** Right-aligned hint (hotkey). */
  hint?: string;
}

let open: { el: HTMLElement; off: () => void } | null = null;

export function closePopMenu(): void {
  if (!open) return;
  open.off();
  open.el.remove();
  open = null;
}

export function isPopMenuOpen(): boolean {
  return !!open;
}

/** Show a menu at screen point (x, y). */
export function popMenu(x: number, y: number, items: PopItem[]): void {
  closePopMenu();
  const menu = document.createElement('div');
  menu.className = 'menu-dropdown pop-menu';
  menu.setAttribute('role', 'menu');
  let first = true;
  for (const it of items) {
    if (it.separator && !first) menu.append(Object.assign(document.createElement('div'), { className: 'menu-sep' }));
    first = false;
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'menu-item';
    b.setAttribute('role', 'menuitem');
    b.disabled = !!it.disabled;
    const check = document.createElement('span');
    check.className = 'menu-check';
    check.textContent = it.checked ? '✓' : '';
    const label = document.createElement('span');
    label.className = 'menu-label';
    label.textContent = it.label;
    const key = document.createElement('span');
    key.className = 'menu-key';
    key.textContent = it.hint ?? '';
    b.append(check, label, key);
    b.addEventListener('click', () => {
      closePopMenu();
      it.run?.();
    });
    menu.append(b);
  }
  document.body.append(menu);
  // Keep it on screen.
  const r = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(2, Math.min(x, window.innerWidth - r.width - 4))}px`;
  menu.style.top = `${Math.max(2, Math.min(y, window.innerHeight - r.height - 4))}px`;
  const onDown = (e: Event): void => {
    if (!menu.contains(e.target as Node)) closePopMenu();
  };
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closePopMenu();
    }
  };
  const onBlur = (): void => closePopMenu();
  setTimeout(() => document.addEventListener('pointerdown', onDown, true), 0);
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('blur', onBlur);
  open = {
    el: menu,
    off: () => {
      document.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('blur', onBlur);
    },
  };
}
