// The desktop app's native menu bar. The renderer resolves the same Chief
// menu tree the HTML menu bar uses (menu-model.ts), serialises it (labels,
// access keys, accelerators, enabled/checked, icons as PNG data URLs) and
// sends it to the Electron main process over IPC ('menu:set'); main builds it
// with Menu.buildFromTemplate and sends clicks back ('menu:invoke'). The
// template is re-sent (debounced) whenever app state may have changed, and
// only when it actually differs. Keys stay with the renderer's key router:
// main registers no accelerators, so nothing runs twice.

import type { App } from '../app';
import { commands, sidePanels, toolGroups, tools, workspaceViews } from '../registry';
import { isDialogOpen, onDialogStackChange } from './dialog';
import { resolveMenus, toNativeTemplate, type MenuEnv, type NativeItem } from './menu-model';

/** Every item disabled (same structure, so main patches it in place): the menu bar while a modal dialog is up. */
function disabledTemplate(items: NativeItem[]): NativeItem[] {
  return items.map((it) => {
    if (it.type === 'separator') return it;
    const out: NativeItem = { ...it };
    // Top-level menus stay openable (they are only containers); their items grey out.
    if (out.submenu) out.submenu = disabledTemplate(out.submenu);
    else out.enabled = false;
    return out;
  });
}

/** What electron/preload.cjs exposes as `window.desktop.menu`. */
export interface NativeMenuApi {
  /** Replace the native menu bar. */
  set(template: NativeItem[]): void;
  /** A native menu item was clicked (its id). */
  onInvoke(fn: (id: string) => void): void;
  /** A native menu is about to show: refresh enabled/checked states. */
  onWillShow?(fn: () => void): void;
}

export function nativeMenuApi(): NativeMenuApi | undefined {
  const d = (window as unknown as { desktop?: { menu?: NativeMenuApi } }).desktop;
  return d?.menu && typeof d.menu.set === 'function' ? d.menu : undefined;
}

export class NativeMenuBridge {
  private actions = new Map<string, () => void>();
  private last = '';
  private timer = 0;
  private icons = new IconRasterizer(() => this.refreshSoon());

  constructor(
    private app: App,
    private api: NativeMenuApi,
    private env: MenuEnv,
  ) {
    api.onInvoke((id) => this.invoke(id));
    // Always re-send on show: Electron flips a checkbox before its click is
    // handled, so an unchanged state must still be pushed back.
    api.onWillShow?.(() => this.refresh(true));
    // Chief (like any native Windows program) greys its menu bar while a modal dialog is up.
    onDialogStackChange(() => this.refresh(true));
    const soon = (): void => this.refreshSoon();
    app.store.onChange(soon);
    app.editor.onSelectionChange(soon);
    app.editor.onToolChange(soon);
    app.prefs.onChange(soon);
    for (const reg of [commands, tools, toolGroups, sidePanels, workspaceViews]) reg.onChange(soon);
    window.addEventListener('focus', soon);
    // Layout switches, 3D modes, view tabs... have no common event: poll
    // cheaply as well (a template is only sent when something changed).
    window.setInterval(() => this.refresh(), 700);
  }

  /** Debounced refresh. */
  refreshSoon(): void {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.refresh(), 60);
  }

  /** Resolve the menus now and send them if anything changed. */
  refresh(force = false): void {
    window.clearTimeout(this.timer);
    let template: NativeItem[];
    try {
      const resolved = resolveMenus(this.app, this.env);
      template = toNativeTemplate(resolved.tops, (svg, pressed) => this.icons.get(svg, pressed));
      this.actions = resolved.actions;
    } catch (err) {
      console.error('Building the native menu failed', err);
      return;
    }
    if (isDialogOpen()) template = disabledTemplate(template);
    const text = JSON.stringify(template);
    if (text === this.last && !force) return;
    this.last = text;
    this.api.set(template);
  }

  private invoke(id: string): void {
    // Nothing runs behind a modal dialog (the template is greyed; this guards a stale click).
    if (isDialogOpen()) {
      this.refresh(true);
      return;
    }
    // macOS app menu items.
    if (id === 'app:about' || id === 'app:prefs') {
      this.app.runCommand(id === 'app:about' ? 'help.about' : 'edit.prefs');
      return;
    }
    let run = this.actions.get(id);
    if (!run) {
      // Clicked an item from an older template: resolve again.
      this.actions = resolveMenus(this.app, this.env).actions;
      run = this.actions.get(id);
    }
    if (run) run();
    // Re-send even when nothing changed: Electron already flipped the clicked check box.
    this.last = '';
    this.refreshSoon();
  }
}

/** Renders SVG icons to 32×32 PNG data URLs (16 px at 2x) for native menus. */
class IconRasterizer {
  private cache = new Map<string, string | null>();

  constructor(private onReady: () => void) {}

  get(svg: string, pressed = false): string | undefined {
    if (!svg.trim().startsWith('<svg')) return undefined;
    const color = iconColor();
    const key = `${color}|${pressed ? 1 : 0}|${svg}`;
    const hit = this.cache.get(key);
    if (hit !== undefined) return hit ?? undefined;
    this.cache.set(key, null);
    void this.render(resolveCssVars(svg), color, pressed).then((url) => {
      this.cache.set(key, url);
      if (url) this.onReady();
    });
    return undefined;
  }

  private async render(svg: string, color: string, pressed: boolean): Promise<string | null> {
    try {
      const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
      const root = doc.documentElement;
      if (root.nodeName.toLowerCase() !== 'svg' || doc.querySelector('parsererror')) return null;
      root.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
      root.setAttribute('width', '32');
      root.setAttribute('height', '32');
      root.setAttribute('color', color);
      root.setAttribute('style', `color:${color}`);
      const text = new XMLSerializer().serializeToString(root);
      const img = new Image();
      img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
      await img.decode();
      const c = document.createElement('canvas');
      c.width = 32;
      c.height = 32;
      const ctx = c.getContext('2d');
      if (!ctx) return null;
      if (pressed) {
        // Windows draws a checked menu item that has an image as a framed, highlighted square.
        const dark = color !== '#1a1a1a';
        ctx.fillStyle = dark ? 'rgba(98,162,228,0.35)' : 'rgba(0,120,215,0.18)';
        ctx.fillRect(0, 0, 32, 32);
        ctx.strokeStyle = dark ? '#62a2e4' : '#0078d7';
        ctx.lineWidth = 2;
        ctx.strokeRect(1, 1, 30, 30);
        ctx.drawImage(img, 3, 3, 26, 26);
      } else ctx.drawImage(img, 0, 0, 32, 32);
      return c.toDataURL('image/png');
    } catch {
      return null;
    }
  }
}

/** Replace `var(--name,fallback)` with the page's current value, so icons follow the theme in a standalone image. */
function resolveCssVars(svg: string): string {
  let style: CSSStyleDeclaration | null = null;
  try {
    style = getComputedStyle(document.documentElement);
  } catch {
    style = null;
  }
  return svg.replace(/var\((--[\w-]+),\s*([^)]+)\)/g, (_m, name: string, fallback: string) => style?.getPropertyValue(name).trim() || fallback.trim());
}

function iconColor(): string {
  const theme = document.documentElement.dataset.theme;
  const dark = theme === 'dark' || (theme !== 'light' && window.matchMedia?.('(prefers-color-scheme: dark)').matches);
  return dark ? '#e6e6e6' : '#1a1a1a';
}
