// The "Doors & Windows" side panel: every registered opening style grouped by
// category with elevation thumbnails. Clicking a style starts placing it; with
// doors or windows selected it replaces their style instead (like Chief
// Architect's Replace from Library).

import type { App } from '../../core/app';
import { openingStyles, registerSidePanel, type OpeningStyle } from '../../core/registry';
import { formatLength } from '../../core/units';
import { startPlacingOpening } from '../openings/index';
import { elevationSvg } from './elevation';
import { applyStyle } from './props';
import { sizeCode } from './shapes';
import { specs, type StyleSpec } from './styles';

const open = new Set<string>(['Doors', 'Doors/Hinged', 'Windows', 'Windows/Hung & Fixed']);
let query = '';
const thumbs = new Map<string, string>();

function specForStyle(s: OpeningStyle): StyleSpec {
  return (
    specs.get(s.id) ?? {
      id: s.id,
      kind: s.kind,
      label: s.label,
      category: s.category ?? 'Other',
      order: s.order ?? 0,
      defaults: s.defaults,
      family: s.kind === 'window' ? 'win-fixed' : s.kind === 'door' ? 'hinged' : 'cased',
      cost: 0,
    }
  );
}

function thumb(s: OpeningStyle): string {
  let t = thumbs.get(s.id);
  if (!t) {
    t = elevationSvg(specForStyle(s), null, 52, 52);
    thumbs.set(s.id, t);
  }
  return t;
}

openingStyles.onChange(() => thumbs.clear());

function selectedOpenings(app: App): string[] {
  return app.selection.filter((r) => r.type === 'opening' && app.store.opening(r.id)).map((r) => r.id);
}

function choose(app: App, s: OpeningStyle): void {
  const ids = selectedOpenings(app);
  if (!ids.length) {
    startPlacingOpening(app, s.id);
    return;
  }
  app.store.commit((d) => {
    for (const id of ids) {
      const x = d.openings.find((o) => o.id === id);
      if (x) applyStyle(x, s.id);
    }
  });
  app.ui.toast(`Changed ${ids.length === 1 ? 'the selected opening' : `${ids.length} openings`} to ${s.label}.`, 'success');
}

function item(app: App, s: OpeningStyle): HTMLElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'lib-item dwl-item';
  const spec = specs.get(s.id);
  b.title = `${s.label} — ${sizeCode(s.defaults.width, s.defaults.height)} (${formatLength(s.defaults.width)} × ${formatLength(s.defaults.height)})${spec?.note ? `\n${spec.note}` : ''}`;
  const pic = document.createElement('span');
  pic.className = 'dwl-thumb';
  pic.innerHTML = thumb(s);
  const label = document.createElement('span');
  label.textContent = s.label;
  b.append(pic, label);
  b.addEventListener('click', () => choose(app, s));
  return b;
}

function render(app: App, el: HTMLElement): void {
  const root = document.createElement('div');
  root.className = 'library dwl-panel';
  const search = document.createElement('input');
  search.className = 'fld-input wide';
  search.placeholder = 'Search doors, windows, openings…';
  search.value = query;
  search.addEventListener('keydown', (e) => e.stopPropagation());
  const results = document.createElement('div');
  results.className = 'lib-results';
  const sel = selectedOpenings(app);
  const note = document.createElement('p');
  note.className = 'dwl-note' + (sel.length ? ' active' : '');
  note.textContent = sel.length
    ? `Click a style to change the ${sel.length === 1 ? 'selected opening' : `${sel.length} selected openings`}.`
    : 'Click a style, then click a wall to place it. Select doors or windows first to change their style.';
  root.append(search, note, results);
  el.append(root);

  const fill = (): void => {
    results.replaceChildren();
    const q = query.trim().toLowerCase();
    const all = openingStyles.all().sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || a.label.localeCompare(b.label));
    if (q) {
      const words = q.split(/\s+/);
      const hits = all.filter((s) => {
        const sp = specs.get(s.id);
        const hay = `${s.label} ${s.category ?? ''} ${s.kind} ${(sp?.keywords ?? []).join(' ')} ${sizeCode(s.defaults.width, s.defaults.height)}`.toLowerCase();
        return words.every((w) => hay.includes(w));
      });
      const grid = document.createElement('div');
      grid.className = 'lib-grid';
      for (const s of hits) grid.append(item(app, s));
      results.append(hits.length ? grid : Object.assign(document.createElement('p'), { className: 'muted', textContent: 'Nothing matches.' }));
      return;
    }
    // Category tree: top level (Doors, Windows, Openings) then subcategories.
    const tree = new Map<string, Map<string, OpeningStyle[]>>();
    for (const s of all) {
      const [top, sub = ''] = (s.category ?? (s.kind === 'window' ? 'Windows' : 'Doors')).split('/');
      const m = tree.get(top) ?? new Map<string, OpeningStyle[]>();
      const list = m.get(sub) ?? [];
      list.push(s);
      m.set(sub, list);
      tree.set(top, m);
    }
    const tops = [...tree.keys()].sort((a, b) => ['Doors', 'Windows', 'Openings'].indexOf(a) - ['Doors', 'Windows', 'Openings'].indexOf(b) || a.localeCompare(b));
    for (const top of tops) {
      const det = document.createElement('details');
      det.className = 'lib-cat';
      det.open = open.has(top);
      const sum = document.createElement('summary');
      sum.textContent = top;
      det.append(sum);
      det.addEventListener('toggle', () => (det.open ? open.add(top) : open.delete(top)));
      const subs = tree.get(top)!;
      for (const [sub, list] of subs) {
        let host: HTMLElement = det;
        if (sub) {
          const path = `${top}/${sub}`;
          const sd = document.createElement('details');
          sd.className = 'lib-cat';
          sd.open = open.has(path);
          const ss = document.createElement('summary');
          ss.textContent = sub;
          sd.append(ss);
          sd.addEventListener('toggle', () => (sd.open ? open.add(path) : open.delete(path)));
          det.append(sd);
          host = sd;
        }
        const grid = document.createElement('div');
        grid.className = 'lib-grid';
        for (const s of list) grid.append(item(app, s));
        host.append(grid);
      }
      results.append(det);
    }
  };
  search.addEventListener('input', () => {
    query = search.value;
    fill();
  });
  fill();
}

registerSidePanel({ id: 'openings-library', label: 'Doors & Windows', order: 12, render });
