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
import { resolveMenus, toNativeTemplate, type MenuEnv, type NativeItem } from './menu-model';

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
    api.onWillShow?.(() => this.refresh());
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
  refresh(): void {
    window.clearTimeout(this.timer);
    let template: NativeItem[];
    try {
      const resolved = resolveMenus(this.app, this.env);
      template = toNativeTemplate(resolved.tops, (svg) => this.icons.get(svg));
      this.actions = resolved.actions;
    } catch (err) {
      console.error('Building the native menu failed', err);
      return;
    }
    const text = JSON.stringify(template);
    if (text === this.last) return;
    this.last = text;
    this.api.set(template);
  }

  private invoke(id: string): void {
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
    this.refreshSoon();
  }
}

/** Renders SVG icons to 32×32 PNG data URLs (16 px at 2x) for native menus. */
class IconRasterizer {
  private cache = new Map<string, string | null>();

  constructor(private onReady: () => void) {}

  get(svg: string): string | undefined {
    if (!svg.trim().startsWith('<svg')) return undefined;
    const color = iconColor();
    const key = `${color}|${svg}`;
    const hit = this.cache.get(key);
    if (hit !== undefined) return hit ?? undefined;
    this.cache.set(key, null);
    void this.render(svg, color).then((url) => {
      this.cache.set(key, url);
      if (url) this.onReady();
    });
    return undefined;
  }

  private async render(svg: string, color: string): Promise<string | null> {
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
      ctx.drawImage(img, 0, 0, 32, 32);
      return c.toDataURL('image/png');
    } catch {
      return null;
    }
  }
}

function iconColor(): string {
  const theme = document.documentElement.dataset.theme;
  const dark = theme === 'dark' || (theme !== 'light' && window.matchMedia?.('(prefers-color-scheme: dark)').matches);
  return dark ? '#e6e6e6' : '#1a1a1a';
}
