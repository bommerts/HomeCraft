// Tool Search (docs/UI-REFERENCE.md §3.3, manual p.19): a search field
// right-aligned on the first toolbar row. Typing drops down a live list of
// tools and commands whose name or description matches; each row shows the
// icon, the name, where it lives (grey) and its hotkey. Up/Down move,
// Enter runs, Esc closes. Ctrl+F focuses the field.

import type { App } from '../app';
import { commands, tools } from '../registry';
import { familyOf, placedIds } from './toolbar-layout';
import { hotkeyText } from './key-router';
import { activate, TOOLBAR_LABELS } from './toolbar';
import { designedIcon, iconFor } from './icons';
import { fallbackPath, isDynamicRef, type MenuSpec } from './menu-bar';
import { layoutWithFallbacks, parseAccessLabel } from './menu-model';

export interface SearchItem {
  id: string;
  kind: 'tool' | 'command';
  label: string;
  description: string;
  path: string;
  hotkey: string;
}

/** Short descriptions (Chief's wording) for tools that have none of their own. */
export const TOOL_DESCRIPTIONS: Record<string, string> = {
  select: 'Select objects to edit them; drag to move, drag empty space to select an area.',
  wall: 'Draw straight exterior walls; click at each corner, right-click or double-click to finish.',
  'interior-wall': 'Draw straight interior walls (partitions).',
  divider: 'Draw an invisible wall that divides a space into separate rooms.',
  'room-rect': 'Drag a rectangle to create a room enclosed by four walls.',
  railing: 'Draw a straight railing.',
  deck: 'Draw a polygon shaped deck with framing and planking.',
  porch: 'Draw a covered porch.',
  patio: 'Draw a patio slab.',
  door: 'Place a hinged door in a wall.',
  opening: 'Place a doorway (an opening without a door) in a wall.',
  'sliding-door': 'Place a sliding glass door in a wall.',
  'garage-door': 'Place a sectional garage door in a wall.',
  window: 'Place a window in a wall.',
  'bay-window': 'Place a bay window (three angled units).',
  'bow-window': 'Place a bow window (curved series of units).',
  'cabinet-base': 'Place base cabinets against walls; they snap to walls and other cabinets.',
  'cabinet-wall': 'Place wall (upper) cabinets.',
  'cabinet-tall': 'Place full height (pantry) cabinets.',
  'cabinet-island': 'Place a free-standing island cabinet.',
  'cabinet-vanity': 'Place a bathroom vanity cabinet.',
  soffit: 'Place a soffit box against a ceiling.',
  stair: 'Click and drag to draw a straight flight of stairs.',
  'stair-l': 'Draw L-shaped stairs with a landing.',
  'stair-u': 'Draw U-shaped (switchback) stairs.',
  'stair-curved': 'Draw curved stairs.',
  'stair-winder': 'Draw stairs that turn with winder treads.',
  'stair-spiral': 'Place a spiral staircase.',
  landing: 'Draw a stair landing.',
  ramp: 'Draw a ramp.',
  'roof-plane': 'Draw a roof plane manually.',
  skylight: 'Place a skylight in a roof plane.',
  dormer: 'Place an automatic dormer on a roof plane.',
  beam: 'Draw a floor or ceiling beam.',
  column: 'Place a post or column.',
  outlet: 'Place electrical outlets (receptacles).',
  switch: 'Place light switches.',
  light: 'Place ceiling and wall lights.',
  wire: 'Connect switches to lights with an electrical connection.',
  pipe: 'Draw plumbing pipes.',
  duct: 'Draw HVAC ducts.',
  'dim-manual': 'Draw a dimension line between two points.',
  'dim-end-to-end': 'Dimension wall to wall along a line.',
  'dim-interior': 'Dimension interior room sizes between wall surfaces.',
  'dim-angular': 'Dimension an angle.',
  'dim-tape': 'Measure a distance without placing a dimension.',
  text: 'Place a text label.',
  callout: 'Place a callout (detail reference).',
  label: 'Place a marker (tag) with text.',
  arrow: 'Draw a text line with an arrow.',
  'north-arrow': 'Place a north pointer.',
  'revision-cloud': 'Draw a revision cloud around changes.',
  'cad-line': 'Draw CAD lines.',
  'cad-polyline': 'Draw a CAD polyline.',
  'cad-arc': 'Draw a CAD arc through three points.',
  'cad-rect': 'Draw a rectangular polyline.',
  'cad-circle': 'Draw a CAD circle.',
  camera: 'Draw a full camera: click and drag a line of sight in plan.',
  section: 'Draw a cross section/elevation line in plan.',
  'wall-elevation': 'Click a wall to create its elevation view.',
  'walk-path': 'Draw a walkthrough path for a camera to follow.',
  paint: 'Paint materials onto surfaces in 3D views.',
  'paint-eyedropper': 'Pick up the material of a surface for the Material Painter.',
  'site-terrain-perimeter': 'Draw the terrain perimeter that defines the site.',
  'site-elev-point': 'Place an elevation point to shape the terrain.',
  'site-elev-line': 'Draw an elevation line (contour) to shape the terrain.',
  'site-hill': 'Place a hill terrain modifier.',
  'site-valley': 'Place a valley terrain modifier.',
  'site-raised': 'Place a raised region.',
  'site-lowered': 'Place a lowered region.',
  'site-flat': 'Place a flat region (building pad).',
  'site-patio': 'Draw a paved terrain feature.',
  'site-path': 'Draw a garden path of stepping stones.',
  'site-driveway': 'Draw a straight driveway.',
  'site-sidewalk': 'Draw a straight sidewalk.',
  'site-fence': 'Draw a fence.',
  'site-property-line': 'Draw a property line.',
  'window-zoom': 'Drag a rectangle to zoom into it.',
  'window-pan': 'Drag to move the view.',
};

/** Chief label and menu path ("Build › Door") of every id the menu bar places, from the resolved Chief menus. */
function menuIndex(): Map<string, { label: string; path: string }> {
  const out = new Map<string, { label: string; path: string }>();
  const clean = (l: string): string => parseAccessLabel(l).label.replace(/…$/, '');
  const walk = (items: readonly MenuSpec[], path: string[]): void => {
    for (const it of items) {
      if (it.kind === 'sub') walk(it.items, [...path, clean(it.label)]);
      else if (it.kind === 'item') {
        for (const ref of it.refs) {
          const id = ref.startsWith('tool:') ? ref.slice(5) : ref;
          if (ref.startsWith('panel:') || ref.startsWith('view:') || out.has(id)) continue;
          out.set(id, { label: clean(it.label), path: path.join(' › ') });
        }
      }
    }
  };
  try {
    for (const top of layoutWithFallbacks()) walk(top.items, [clean(top.label)]);
  } catch (err) {
    console.error(err);
  }
  return out;
}

function pathOf(id: string, kind: 'tool' | 'command', placed: Map<string, string>, menus: Map<string, { label: string; path: string }>): string {
  const m = menus.get(id);
  if (m?.path) return m.path;
  const fam = familyOf(id);
  if (fam) return `${placed.get(id)?.split(' › ')[0] ?? 'Toolbar'} › ${fam.label}`;
  // Never the old menu names (Openings, Interior, Annotate, Site): map them onto Chief's menus.
  if (kind === 'command') {
    const c = commands.get(id);
    return c ? fallbackPath(c.menu, c.label).join(' › ') : '';
  }
  const t = tools.get(id);
  return t?.menu ? fallbackPath(t.menu, t.label).join(' › ') : placed.get(id) ?? '';
}

/** Everything Tool Search can find: tools (not internal modes) and commands. */
export function searchIndex(): SearchItem[] {
  const placed = placedIds();
  const menus = menuIndex();
  const out: SearchItem[] = [];
  for (const t of tools.all()) {
    if (t.id === 'place-object' || t.id === 'place-opening' || t.id === 'paste-mode' || t.id.startsWith('edit-')) continue;
    out.push({
      id: t.id,
      kind: 'tool',
      label: menus.get(t.id)?.label ?? TOOLBAR_LABELS[t.id] ?? t.label,
      description: t.description ?? TOOL_DESCRIPTIONS[t.id] ?? '',
      path: pathOf(t.id, 'tool', placed, menus),
      hotkey: hotkeyText(t.id) ?? '',
    });
  }
  for (const c of commands.all()) {
    // The open-view list and side-window toggles the menus show dynamically; retired panels.
    if (isDynamicRef(c.id) && !menus.has(c.id)) continue;
    if (!menus.has(c.id) && !familyOf(c.id) && !placed.has(c.id) && /^(View|Window)\/Side Windows/.test(c.menu)) continue;
    out.push({
      id: c.id,
      kind: 'command',
      label: menus.get(c.id)?.label ?? (TOOLBAR_LABELS[c.id] ?? c.label).replace(/…$/, ''),
      description: c.description ?? '',
      path: pathOf(c.id, 'command', placed, menus),
      hotkey: hotkeyText(c.id) ?? '',
    });
  }
  return out;
}

/**
 * Rank items for a query: exact name, name prefix, every word a word prefix
 * of the name, name contains, then name + description + path contain every
 * word. Pure, so it is unit-tested.
 */
export function rankMatches(query: string, items: SearchItem[], limit = 14): SearchItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const words = q.split(/\s+/).filter(Boolean);
  const scored: { it: SearchItem; s: number }[] = [];
  for (const it of items) {
    const name = it.label.toLowerCase();
    const nameWords = name.split(/[^a-z0-9°]+/).filter(Boolean);
    const hay = `${name} ${it.description.toLowerCase()} ${it.path.toLowerCase()}`;
    let s = 0;
    if (name === q) s = 100;
    else if (name.startsWith(q)) s = 80;
    else if (words.every((w) => nameWords.some((nw) => nw.startsWith(w)))) s = 60;
    else if (name.includes(q)) s = 40;
    else if (words.every((w) => hay.includes(w))) s = 20;
    if (!s) continue;
    if (it.kind === 'tool') s += 2;
    // Prefer what is on a toolbar (Chief's Tool Search finds toolbar tools first).
    if (it.path.includes(' › ') && familyOf(it.id)) s += 1;
    scored.push({ it, s });
  }
  scored.sort((a, b) => b.s - a.s || a.it.label.length - b.it.label.length || a.it.label.localeCompare(b.it.label));
  // One row per name: a toolbar tool and its menu preset (e.g. two "Garage Door"s) are the same thing to the user.
  const seen = new Set<string>();
  const out: SearchItem[] = [];
  for (const { it } of scored) {
    const k = it.label.toLowerCase();
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(it);
    if (out.length >= limit) break;
  }
  return out;
}

export class ToolSearch {
  readonly el: HTMLElement;
  private input: HTMLInputElement;
  private list: HTMLElement | null = null;
  private results: SearchItem[] = [];
  private index = 0;

  constructor(private app: App) {
    const wrap = document.createElement('div');
    wrap.className = 'tool-search';
    wrap.title = 'Tool Search (Ctrl+F)';
    const icon = document.createElement('span');
    icon.className = 'ts-icon';
    icon.innerHTML = iconFor('tools.toolSearch');
    const input = document.createElement('input');
    input.type = 'search';
    input.placeholder = 'Search';
    input.setAttribute('aria-label', 'Tool Search');
    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-autocomplete', 'list');
    input.setAttribute('aria-expanded', 'false');
    input.spellcheck = false;
    input.autocomplete = 'off';
    wrap.append(icon, input);
    this.el = wrap;
    this.input = input;
    input.addEventListener('input', () => this.update());
    input.addEventListener('focus', () => {
      if (input.value) this.update();
    });
    input.addEventListener('blur', () => setTimeout(() => this.close(), 120));
    input.addEventListener('keydown', (e) => this.onKey(e));
    document.addEventListener('pointerdown', (e) => {
      const t = e.target as Node | null;
      if (this.list && t && !this.list.contains(t) && !wrap.contains(t)) this.close();
    });
  }

  private onKey(e: KeyboardEvent): void {
    e.stopPropagation();
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!this.results.length) return;
      this.index = (this.index + (e.key === 'ArrowDown' ? 1 : this.results.length - 1)) % this.results.length;
      this.highlight();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const it = this.results[this.index];
      if (it) this.run(it);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      this.input.value = '';
      this.close();
      this.input.blur();
    }
  }

  private update(): void {
    this.results = rankMatches(this.input.value, searchIndex());
    this.index = 0;
    this.render();
  }

  private render(): void {
    if (!this.results.length) {
      if (this.input.value.trim()) this.showEmpty();
      else this.close();
      return;
    }
    const list = this.ensureList();
    list.replaceChildren();
    this.results.forEach((it, i) => {
      const row = document.createElement('div');
      row.className = 'ts-row';
      row.setAttribute('role', 'option');
      row.id = `ts-opt-${i}`;
      const enabled = this.enabled(it);
      if (!enabled) row.classList.add('disabled');
      row.innerHTML = `<span class="ico">${designedIcon(it.id) ?? ''}</span><span class="ts-text"><span class="ts-label"></span><span class="ts-path"></span></span><span class="ts-key"></span>`;
      row.querySelector('.ts-label')!.textContent = it.label;
      row.querySelector('.ts-path')!.textContent = it.path;
      row.querySelector('.ts-key')!.textContent = it.hotkey;
      if (it.description) row.title = it.description;
      row.addEventListener('pointerdown', (e) => e.preventDefault());
      row.addEventListener('click', () => this.run(it));
      row.addEventListener('pointerenter', () => {
        this.index = i;
        this.highlight();
      });
      list.append(row);
    });
    this.highlight();
  }

  private showEmpty(): void {
    const list = this.ensureList();
    list.replaceChildren(Object.assign(document.createElement('div'), { className: 'ts-empty', textContent: 'No tools found' }));
  }

  private ensureList(): HTMLElement {
    if (!this.list) {
      const l = document.createElement('div');
      l.className = 'ts-results';
      l.setAttribute('role', 'listbox');
      document.body.append(l);
      this.list = l;
      this.input.setAttribute('aria-expanded', 'true');
    }
    const r = this.el.getBoundingClientRect();
    const w = Math.max(r.width, 340);
    this.list.style.width = `${w}px`;
    this.list.style.left = `${Math.max(4, Math.min(window.innerWidth - w - 4, r.right - w))}px`;
    this.list.style.top = `${r.bottom + 2}px`;
    return this.list;
  }

  private highlight(): void {
    this.list?.querySelectorAll('.ts-row').forEach((row, i) => row.classList.toggle('active', i === this.index));
    this.input.setAttribute('aria-activedescendant', `ts-opt-${this.index}`);
    this.list?.querySelector('.ts-row.active')?.scrollIntoView({ block: 'nearest' });
  }

  private enabled(it: SearchItem): boolean {
    if (it.kind !== 'command') return true;
    const c = commands.get(it.id);
    try {
      return !!c && (c.enabled ? c.enabled(this.app) : true);
    } catch {
      return false;
    }
  }

  private run(it: SearchItem): void {
    if (!this.enabled(it)) {
      this.app.ui.toast(`${it.label} is not available right now.`);
      return;
    }
    this.input.value = '';
    this.close();
    this.input.blur();
    activate(this.app, it.id);
  }

  private close(): void {
    this.list?.remove();
    this.list = null;
    this.results = [];
    this.input.setAttribute('aria-expanded', 'false');
  }
}
