// Chief Architect's Edit Toolbar tools (docs/CHIEF-UI.md §4.2-4.3), built on
// the EntityType hooks every feature already provides (translate, rotate,
// copy/paste, remove, open) plus thin wrappers around existing commands
// (Change Hinge/Swing Side, Reverse Layers, room ceilings, Calculate
// Materials...). Click modes (Point to Point Move, Center Object, Add Break,
// Make Parallel/Perpendicular, Reflect) are temporary plan tools that keep
// the selection they were started with and return to Select Objects.

import type { App } from './app';
import { primBounds, type DrawingBuilder, type EntityRef } from './drawing';
import { editTools, registerEditTool, type EditTool } from './edit-tools';
import { add, closestOnSegment, dist, dot, norm, scale, sub, v, type Vec2 } from './geometry';
import { splitWall, type Wall } from './model';
import { commands, entityTypes, registerTool, type DragSession, type ToolPointer } from './registry';
import { primHit } from './render2d';
import { parseAngle, parseLength, formatLength } from './units';
import { sectionsFor } from './ui/panels';
import { renderSections } from './ui/fields';

type Bounds = { minX: number; minY: number; maxX: number; maxY: number };
const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;
const sameRef = (a: EntityRef, b: EntityRef): boolean => a.type === b.type && a.id === b.id;

// ---------------------------------------------------------------- helpers

function titleOf(app: App, r: EntityRef): string {
  try {
    return entityTypes.get(r.type)?.title(app, r.id) ?? r.type;
  } catch {
    return r.type;
  }
}

/** Plan bounds of an entity: its `bounds` hook, else the bounds of its prims on screen. */
export function boundsOf(app: App, r: EntityRef): Bounds | null {
  const t = entityTypes.get(r.type);
  try {
    const b = t?.bounds?.(app, r.id);
    if (b) return b;
  } catch (err) {
    console.error(err);
  }
  return primBounds(app.editor.prims.filter((p) => p.ref && sameRef(p.ref, r)));
}

function unionBounds(list: (Bounds | null)[]): Bounds | null {
  const bs = list.filter((b): b is Bounds => !!b);
  if (!bs.length) return null;
  return {
    minX: Math.min(...bs.map((b) => b.minX)),
    minY: Math.min(...bs.map((b) => b.minY)),
    maxX: Math.max(...bs.map((b) => b.maxX)),
    maxY: Math.max(...bs.map((b) => b.maxY)),
  };
}

const centerOf = (b: Bounds): Vec2 => v((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2);

/** Layers the entity is drawn on (the `layerOf` hook, else its prims' layers). */
export function layersOf(app: App, r: EntityRef): string[] {
  const t = entityTypes.get(r.type);
  try {
    const l = t?.layerOf?.(app, r.id);
    if (l) return Array.isArray(l) ? l : [l];
  } catch {
    // fall through
  }
  return [...new Set(app.editor.prims.filter((p) => p.ref && sameRef(p.ref, r)).map((p) => p.layer))];
}

const has = (r: EntityRef, hook: 'translate' | 'rotate' | 'copy' | 'remove' | 'reflect'): boolean => {
  const t = entityTypes.get(r.type);
  if (!t) return false;
  if (hook === 'copy') return !!t.copy && !!t.paste;
  return !!t[hook];
};

function translateRefs(app: App, refs: EntityRef[], delta: Vec2): void {
  if (!delta.x && !delta.y) return;
  const sel = app.editor.withFollowers(refs).filter((r) => has(r, 'translate'));
  app.store.commit((d) => {
    for (const r of sel) entityTypes.get(r.type)!.translate!(d, r.id, delta, sel);
  });
}

/** Re-select refs that still exist (after a click mode ends). */
function reselect(app: App, refs: EntityRef[]): void {
  app.select(refs.filter((r) => entityTypes.get(r.type)?.exists(app, r.id)));
}

const planVisible = (app: App): boolean => app.layout === 'plan' || app.layout === 'split';

// ---------------------------------------------------------------- Open Object

/**
 * Open Object (Ctrl+E, double-click): the entity's own dialog when it has
 * one, else a Specification dialog built from its property sections.
 */
export function openObject(app: App, refs: EntityRef[]): void {
  if (!refs.length) return;
  const first = refs[0];
  const t = entityTypes.get(first.type);
  if (refs.length === 1 && t?.open) {
    t.open(app, first.id);
    return;
  }
  if (refs.length > 1 && !refs.every((r) => r.type === first.type)) {
    app.ui.showPanel('properties');
    return;
  }
  const title = refs.length > 1 ? `${refs.length} ${titleOf(app, first)} Specification` : `${titleOf(app, first)} Specification`;
  let open = true;
  void app.ui
    .dialog({
      title,
      width: '520px',
      body: (el) => {
        el.classList.add('spec-dialog-body');
        const host = document.createElement('div');
        el.append(host);
        let initial = true;
        const render = (): void => {
          // The dialog body is filled before it is attached; later refreshes only while it is open.
          if (!open || (!initial && !host.isConnected)) return;
          initial = false;
          const active = document.activeElement;
          if (active && host.contains(active) && /INPUT|TEXTAREA|SELECT/.test(active.tagName)) return;
          if (!entityTypes.get(first.type)?.exists(app, first.id)) return;
          host.replaceChildren();
          const sections = sectionsFor(app, first);
          if (sections.length) renderSections(host, sections);
          else {
            const p = document.createElement('p');
            p.className = 'muted';
            p.textContent = 'This object has no editable properties.';
            host.append(p);
          }
        };
        render();
        app.store.onChange(() => setTimeout(render, 0));
      },
      buttons: [{ id: 'ok', label: 'OK', primary: true }],
    })
    .then(() => (open = false));
}

// ---------------------------------------------------------------- Copy/Paste and Multiple Copy modes

/** 'once' = Copy/Paste (the next move leaves a copy), 'multi' = Multiple Copy (every move does). */
let copyMode: 'off' | 'once' | 'multi' = 'off';
const modeListeners: (() => void)[] = [];
export function onEditModeChange(fn: () => void): void {
  modeListeners.push(fn);
}
function setCopyMode(m: typeof copyMode): void {
  copyMode = m;
  for (const fn of modeListeners) fn();
}
export function getCopyMode(): typeof copyMode {
  return copyMode;
}

/** A body-drag that moves the selection and leaves copies where it started. */
function copyDrag(app: App, start: Vec2): DragSession | null {
  const sel = [...app.selection];
  const items = sel
    .filter((r) => has(r, 'copy'))
    .map((r) => {
      try {
        const data = entityTypes.get(r.type)!.copy!(app, r.id, sel);
        return data === null || data === undefined ? null : { type: r.type, data: JSON.parse(JSON.stringify(data)) as unknown };
      } catch {
        return null;
      }
    })
    .filter((x): x is { type: string; data: unknown } => !!x);
  if (!items.length) return null;
  const moving = app.editor.withFollowers(sel).filter((r) => has(r, 'translate'));
  const grid = Number(app.prefs.get('grid')) || 1;
  let applied = v(0, 0);
  const levelId = app.levelId;
  return {
    move: (p) => {
      const raw = sub(p, start);
      const delta = v(Math.round(raw.x / grid) * grid, Math.round(raw.y / grid) * grid);
      const step = sub(delta, applied);
      if (!step.x && !step.y) return;
      const d = app.store.data;
      for (const r of moving) entityTypes.get(r.type)!.translate!(d, r.id, step, moving);
      applied = delta;
    },
    end: () => {
      if (!applied.x && !applied.y) return;
      const d = app.store.data;
      for (const it of items) entityTypes.get(it.type)?.paste?.(d, JSON.parse(JSON.stringify(it.data)), levelId, v(0, 0));
      if (copyMode === 'once') setTimeout(() => setCopyMode('off'), 0);
    },
  };
}

// ---------------------------------------------------------------- Transform/Replicate

async function transformDialog(app: App, refs: EntityRef[]): Promise<void> {
  const b = unionBounds(refs.map((r) => boundsOf(app, r)));
  const center = b ? centerOf(b) : app.editor.mouse;
  const canRotate = refs.some((r) => has(r, 'rotate'));
  const canCopy = refs.some((r) => has(r, 'copy'));
  const inputs: Record<string, HTMLInputElement> = {};
  const row = (host: HTMLElement, key: string, label: string, value: string, enabled = true): void => {
    const lab = document.createElement('label');
    lab.className = 'xf-row';
    const s = document.createElement('span');
    s.textContent = label;
    const inp = document.createElement('input');
    inp.className = 'fld-input';
    inp.value = value;
    inp.disabled = !enabled;
    inp.addEventListener('keydown', (e) => e.stopPropagation());
    inputs[key] = inp;
    lab.append(s, inp);
    host.append(lab);
  };
  const group = (host: HTMLElement, title: string): HTMLElement => {
    const fs = document.createElement('fieldset');
    fs.className = 'xf-group';
    const lg = document.createElement('legend');
    lg.textContent = title;
    fs.append(lg);
    host.append(fs);
    return fs;
  };
  const res = await app.ui.dialog({
    title: 'Transform/Replicate Object',
    width: '420px',
    body: (el) => {
      el.classList.add('xf-dialog');
      const mv = group(el, 'Move');
      row(mv, 'dx', 'X', formatLength(0));
      row(mv, 'dy', 'Y', formatLength(0));
      const rot = group(el, 'Rotate');
      row(rot, 'angle', 'Angle (°, clockwise)', '0', canRotate);
      if (canRotate) {
        const presets = document.createElement('div');
        presets.className = 'xf-presets';
        for (const a of [90, 180, 270]) {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.textContent = `${a}°`;
          btn.addEventListener('click', () => (inputs.angle.value = String(a)));
          presets.append(btn);
        }
        rot.append(presets);
      }
      const rep = group(el, 'Replicate');
      row(rep, 'copies', 'Copies (0 = move the original)', '0', canCopy);
      const note = document.createElement('p');
      note.className = 'muted xf-note';
      note.textContent = 'Each copy is moved and rotated by the amounts above from the previous one. Resize and Reflect are not available for this selection.';
      el.append(note);
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (res !== 'ok') return;
  const dx = parseLength(inputs.dx.value) ?? 0;
  const dy = parseLength(inputs.dy.value) ?? 0;
  const deg = canRotate ? parseAngle(inputs.angle.value) ?? Number(inputs.angle.value) ?? 0 : 0;
  const angle = ((Number.isFinite(deg) ? deg : 0) * Math.PI) / 180;
  const copies = canCopy ? Math.max(0, Math.min(200, Math.round(Number(inputs.copies.value) || 0))) : 0;
  const delta = v(dx, dy);
  if (!copies) {
    const sel = app.editor.withFollowers(refs);
    app.store.commit((d) => {
      if (dx || dy) for (const r of sel) entityTypes.get(r.type)?.translate?.(d, r.id, delta, sel);
      if (angle) for (const r of sel) entityTypes.get(r.type)?.rotate?.(d, r.id, angle, add(center, delta));
    });
    return;
  }
  const items = refs
    .filter((r) => has(r, 'copy'))
    .map((r) => ({ type: r.type, data: entityTypes.get(r.type)!.copy!(app, r.id, refs) }))
    .filter((it) => it.data !== null && it.data !== undefined)
    .map((it) => ({ type: it.type, json: JSON.stringify(it.data) }));
  const created: EntityRef[] = [];
  app.store.commit((d) => {
    for (let i = 1; i <= copies; i++) {
      const off = scale(delta, i);
      for (const it of items) {
        const t = entityTypes.get(it.type);
        const id = t?.paste?.(d, JSON.parse(it.json), app.levelId, off);
        if (!id) continue;
        if (angle && t?.rotate) t.rotate(d, id, angle * i, add(center, off));
        created.push({ type: it.type, id });
      }
    }
  });
  app.select(created.filter((r) => entityTypes.get(r.type)?.exists(app, r.id)));
}

// ---------------------------------------------------------------- click modes

interface ModeState {
  refs: EntityRef[];
  a: Vec2 | null;
}
const mode: ModeState = { refs: [], a: null };

function startMode(app: App, toolId: string, refs: EntityRef[]): void {
  mode.refs = [...refs];
  mode.a = null;
  app.setTool(toolId);
}

function endMode(app: App, refs = mode.refs): void {
  mode.a = null;
  app.setTool('select');
  reselect(app, refs);
}

/** The wall nearest a plan point on the current level (within 10 screen px). */
function wallAt(app: App, p: Vec2): { wall: Wall; point: Vec2 } | null {
  const tol = 10 / app.editor.zoom;
  let best: { wall: Wall; point: Vec2; d: number } | null = null;
  for (const w of app.store.wallsOn(app.levelId)) {
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d <= tol && (!best || c.d < best.d)) best = { wall: w, point: c.point, d: c.d };
  }
  return best;
}

const modeKeys = (app: App, e: KeyboardEvent): boolean => {
  if (e.key === 'Escape') {
    endMode(app);
    return true;
  }
  return false;
};

/** Highlight the objects a click mode works on. */
function drawModeRefs(app: App, d: DrawingBuilder): void {
  const b = unionBounds(mode.refs.map((r) => boundsOf(app, r)));
  if (!b) return;
  const pad = 4 / app.editor.zoom;
  d.with({ layer: 'overlay' }, () =>
    d.rect(b.minX - pad, b.minY - pad, b.maxX - b.minX + pad * 2, b.maxY - b.minY + pad * 2, { stroke: { color: '#2a78d6', width: 1, dash: [4, 3] } }),
  );
}

registerTool({
  id: 'edit-p2p-move',
  label: 'Point to Point Move',
  cursor: 'crosshair',
  description: 'Move the selection from one point to another, using object snaps.',
  hint: () => (mode.a ? 'Click the point to move it to. Esc cancels.' : 'Click a point on or near the selection to move from. Esc cancels.'),
  pointerDown: (app, e) => {
    if (e.button !== 0) return endMode(app);
    const s = e.snap().point;
    if (!mode.a) {
      mode.a = s;
      return;
    }
    translateRefs(app, mode.refs, sub(s, mode.a));
    endMode(app);
  },
  keyDown: modeKeys,
  overlay: (app, d) => {
    drawModeRefs(app, d);
    if (!mode.a) return;
    const m = app.editor.snap(app.editor.mouse).point;
    d.with({ layer: 'overlay' }, () => {
      d.line(mode.a!, m, { color: '#d8392b', width: 1.2, dash: [5, 3] });
      d.circle(mode.a!, 4 / app.editor.zoom, { stroke: { color: '#3a9a3c', width: 1.5 } });
    });
  },
});

registerTool({
  id: 'edit-center',
  label: 'Center Object',
  cursor: 'crosshair',
  description: 'Click a wall to center the selection along it.',
  hint: () => 'Click a wall to center the selection along it. Esc cancels.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return endMode(app);
    const hit = wallAt(app, e.p);
    if (!hit) {
      app.ui.toast('Click a wall to center the selection along it.');
      return;
    }
    const w = hit.wall;
    const L = dist(w.a, w.b);
    const dir = norm(sub(w.b, w.a));
    const openings = mode.refs.filter((r) => r.type === 'opening');
    const others = mode.refs.filter((r) => r.type !== 'opening' && has(r, 'translate'));
    const b = unionBounds(others.map((r) => boundsOf(app, r)));
    app.store.commit((d) => {
      for (const r of openings) {
        const o = d.openings.find((x) => x.id === r.id);
        if (o && o.wallId === w.id) o.offset = L / 2;
      }
      if (b) {
        const t = dot(sub(centerOf(b), w.a), dir);
        const delta = scale(dir, L / 2 - t);
        const sel = app.editor.withFollowers(others);
        for (const r of sel) entityTypes.get(r.type)?.translate?.(d, r.id, delta, sel);
      }
    });
    endMode(app);
  },
  keyDown: modeKeys,
  overlay: drawModeRefs,
});

registerTool({
  id: 'edit-break',
  label: 'Add Break',
  cursor: 'crosshair',
  description: 'Click a wall to break it into two walls at that point.',
  hint: () => 'Click a wall where it should break. Esc cancels.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return endMode(app);
    const hit = wallAt(app, e.p);
    if (!hit) {
      app.ui.toast('Click on a wall to break it.');
      return;
    }
    const s = e.snap({ joints: false, points: false });
    const at = s.kind === 'wall' && s.wallId === hit.wall.id ? s.point : hit.point;
    let ok = false;
    app.store.commit((d) => {
      const w = d.walls.find((x) => x.id === hit.wall.id);
      if (w) ok = !!splitWall(d, w, at);
    });
    if (!ok) app.ui.toast('Too close to the end of the wall to break it.');
    endMode(app, [{ type: 'wall', id: hit.wall.id }]);
  },
  keyDown: modeKeys,
  overlay: drawModeRefs,
});

registerTool({
  id: 'edit-parallel',
  label: 'Make Parallel/Perpendicular',
  cursor: 'crosshair',
  description: 'Click a reference wall; the selected wall turns parallel or perpendicular to it.',
  hint: () => 'Click the wall to make the selection parallel or perpendicular to. Esc cancels.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return endMode(app);
    const hit = wallAt(app, e.p);
    const sel = mode.refs.find((r) => r.type === 'wall');
    const w = sel && app.store.data.walls.find((x) => x.id === sel.id);
    if (!hit || !w || hit.wall.id === w.id) {
      app.ui.toast('Click another wall as the reference.');
      return;
    }
    const ref = Math.atan2(hit.wall.b.y - hit.wall.a.y, hit.wall.b.x - hit.wall.a.x);
    const cur = Math.atan2(w.b.y - w.a.y, w.b.x - w.a.x);
    const quarter = Math.PI / 2;
    const target = ref + Math.round((cur - ref) / quarter) * quarter;
    const angle = target - cur;
    if (Math.abs(angle) > 1e-6) {
      const mid = scale(add(w.a, w.b), 0.5);
      app.store.commit((d) => entityTypes.get('wall')?.rotate?.(d, w.id, angle, mid));
    }
    endMode(app);
  },
  keyDown: modeKeys,
  overlay: drawModeRefs,
});

registerTool({
  id: 'edit-reflect',
  label: 'Reflect About Object',
  cursor: 'crosshair',
  description: 'Click a wall to mirror the selection across it.',
  hint: () => 'Click a wall to reflect the selection across it. Esc cancels.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return endMode(app);
    const hit = wallAt(app, e.p);
    if (!hit) {
      app.ui.toast('Click a wall to reflect about.');
      return;
    }
    const refs = mode.refs.filter((r) => has(r, 'reflect'));
    app.store.commit((d) => {
      for (const r of refs) entityTypes.get(r.type)!.reflect!(d, r.id, hit.wall.a, hit.wall.b);
    });
    endMode(app);
  },
  keyDown: modeKeys,
  overlay: drawModeRefs,
});

// ---------------------------------------------------------------- Select Next Object

let lastClick: Vec2 | null = null;
/** Remember the plan point of the last click (Select Next Object cycles the objects under it). */
export function noteClick(p: Vec2): void {
  lastClick = p;
}

export function selectNext(app: App): boolean {
  const p = lastClick ?? app.editor.mouse;
  const zoom = app.editor.zoom;
  const tol = 4 / zoom;
  const hits: { ref: EntityRef; pick: number }[] = [];
  const seen = new Set<string>();
  const prims = app.editor.prims;
  for (let i = prims.length - 1; i >= 0; i--) {
    const pr = prims[i];
    if (!pr.ref || seen.has(refKey(pr.ref))) continue;
    if (!primHit(pr, p, tol, zoom)) continue;
    seen.add(refKey(pr.ref));
    hits.push({ ref: pr.ref, pick: pr.pick ?? 0 });
  }
  if (!hits.length) return false;
  hits.sort((a, b) => b.pick - a.pick);
  const cur = app.selection[0];
  const idx = cur ? hits.findIndex((h) => sameRef(h.ref, cur)) : -1;
  app.select(hits[(idx + 1) % hits.length].ref);
  return true;
}

// ---------------------------------------------------------------- Align / Distribute

function alignRefs(app: App, refs: EntityRef[], how: 'left' | 'right' | 'top' | 'bottom' | 'centerH' | 'centerV' | 'distH' | 'distV'): void {
  const items = refs.filter((r) => has(r, 'translate')).map((r) => ({ r, b: boundsOf(app, r) })).filter((x): x is { r: EntityRef; b: Bounds } => !!x.b);
  if (items.length < 2) return;
  const all = unionBounds(items.map((x) => x.b))!;
  const deltas = new Map<string, Vec2>();
  if (how === 'distH' || how === 'distV') {
    const key = how === 'distH' ? 'x' : 'y';
    const sorted = [...items].sort((a, b) => centerOf(a.b)[key] - centerOf(b.b)[key]);
    const first = centerOf(sorted[0].b)[key];
    const last = centerOf(sorted[sorted.length - 1].b)[key];
    sorted.forEach((it, i) => {
      const want = first + ((last - first) * i) / (sorted.length - 1);
      const dlt = want - centerOf(it.b)[key];
      deltas.set(refKey(it.r), key === 'x' ? v(dlt, 0) : v(0, dlt));
    });
  } else {
    const c = centerOf(all);
    for (const it of items) {
      const bc = centerOf(it.b);
      const dlt =
        how === 'left' ? v(all.minX - it.b.minX, 0)
        : how === 'right' ? v(all.maxX - it.b.maxX, 0)
        : how === 'top' ? v(0, all.minY - it.b.minY)
        : how === 'bottom' ? v(0, all.maxY - it.b.maxY)
        : how === 'centerH' ? v(c.x - bc.x, 0)
        : v(0, c.y - bc.y);
      deltas.set(refKey(it.r), dlt);
    }
  }
  const moving = items.map((x) => x.r);
  app.store.commit((d) => {
    for (const r of moving) {
      const dl = deltas.get(refKey(r));
      if (dl && (dl.x || dl.y)) entityTypes.get(r.type)!.translate!(d, r.id, dl, moving);
    }
  });
}

// ---------------------------------------------------------------- registration helpers

/** An Edit Toolbar entry that runs an existing command (shown only when it is registered). */
function commandTool(id: string, label: string, order: number, extra: Partial<EditTool> = {}): EditTool {
  const { appliesTo: extraApplies, ...rest } = extra;
  return {
    id,
    label,
    order,
    icon: id,
    ...rest,
    appliesTo: (app, refs) => !!commands.get(id) && (extraApplies ? extraApplies(app, refs) : true),
    enabled: (app) => {
      const c = commands.get(id);
      try {
        return !!c && (c.enabled ? c.enabled(app) : true);
      } catch {
        return false;
      }
    },
    checked: (app) => {
      try {
        return !!commands.get(id)?.checked?.(app);
      } catch {
        return false;
      }
    },
    run: (app) => app.runCommand(id),
  };
}

const isDoor = (app: App, r: EntityRef): boolean => app.store.data.openings.find((x) => x.id === r.id)?.kind === 'door';

// ---------------------------------------------------------------- common tools (§4.2)

registerEditTool({
  id: 'edit.selectNext',
  label: 'Select Next Object',
  order: 10,
  multi: false,
  views: ['plan'],
  hotkey: 'Tab',
  description: 'Select the next object stacked under the last click.',
  run: (app) => void selectNext(app),
});
registerEditTool({
  id: 'edit.openObject',
  label: 'Open Object',
  order: 20,
  hotkey: 'Ctrl+E',
  description: 'Open the specification dialog for the selected object.',
  run: (app, refs) => openObject(app, refs),
});
registerEditTool({
  id: 'edit.copyPaste',
  label: 'Copy/Paste',
  order: 30,
  views: ['plan'],
  description: 'Toggle copy mode: the next move of the selection leaves the original in place.',
  appliesTo: (_app, refs) => refs.some((r) => has(r, 'copy')),
  checked: () => copyMode === 'once',
  run: () => setCopyMode(copyMode === 'once' ? 'off' : 'once'),
});
registerEditTool({
  id: 'edit.delete',
  label: 'Delete',
  order: 40,
  icon: 'edit.delete',
  hotkey: 'Delete',
  description: 'Delete the selected objects.',
  appliesTo: (_app, refs) => refs.some((r) => has(r, 'remove')),
  run: (app) => app.editor.deleteSelection(),
});
registerEditTool({
  id: 'edit.transform',
  label: 'Transform/Replicate Object',
  order: 50,
  description: 'Move, rotate and replicate the selection by exact amounts.',
  appliesTo: (_app, refs) => refs.some((r) => has(r, 'translate') || has(r, 'rotate')),
  run: (app, refs) => transformDialog(app, refs),
});
registerEditTool({
  id: 'edit.multipleCopy',
  label: 'Multiple Copy',
  order: 60,
  views: ['plan'],
  description: 'While on, every drag of the selection leaves a copy behind.',
  appliesTo: (_app, refs) => refs.some((r) => has(r, 'copy')),
  checked: () => copyMode === 'multi',
  run: () => setCopyMode(copyMode === 'multi' ? 'off' : 'multi'),
});
registerEditTool({
  id: 'edit.parallel',
  label: 'Make Parallel/Perpendicular',
  order: 70,
  types: ['wall'],
  multi: false,
  views: ['plan'],
  description: 'Click a reference wall to turn the selected wall parallel or perpendicular to it.',
  run: (app, refs) => startMode(app, 'edit-parallel', refs),
});
registerEditTool({
  id: 'edit.p2pMove',
  label: 'Point to Point Move',
  order: 80,
  views: ['plan'],
  description: 'Move the selection from one snapped point to another.',
  appliesTo: (_app, refs) => refs.some((r) => has(r, 'translate')),
  run: (app, refs) => startMode(app, 'edit-p2p-move', refs),
});
registerEditTool({
  id: 'edit.center',
  label: 'Center Object',
  order: 90,
  views: ['plan'],
  description: 'Click a wall to center the selection along it.',
  appliesTo: (_app, refs) => refs.some((r) => r.type === 'opening' || has(r, 'translate')),
  run: (app, refs) => startMode(app, 'edit-center', refs),
});
registerEditTool({
  id: 'edit.reflect',
  label: 'Reflect About Object',
  order: 100,
  views: ['plan'],
  description: 'Click a wall to mirror the selection across it.',
  enabled: (_app, refs) => refs.every((r) => has(r, 'reflect')),
  run: (app, refs) => startMode(app, 'edit-reflect', refs),
});

// Object-specific (§4.3), between Reflect (100) and Object Layer Properties (500).
registerEditTool({
  id: 'edit.addBreak',
  label: 'Add Break',
  order: 200,
  types: ['wall'],
  multi: false,
  views: ['plan'],
  hotkey: 'Ctrl+B',
  description: 'Click a wall to break it into two walls.',
  run: (app, refs) => startMode(app, 'edit-break', refs),
});
registerEditTool(commandTool('wallTypes.reverseLayers', 'Reverse Layers', 210, { types: ['wall'] }));
registerEditTool(commandTool('openings.flipHinge', 'Change Opening/Hinge Side', 220, { types: ['opening'], appliesTo: (app, refs) => refs.every((r) => isDoor(app, r)) }));
registerEditTool(commandTool('openings.flipSwing', 'Change Swing Side', 221, { types: ['opening'], appliesTo: (app, refs) => refs.every((r) => isDoor(app, r)) }));
registerEditTool({
  id: 'ceilings.menu',
  label: 'Ceiling',
  order: 230,
  types: ['room'],
  description: 'Set the ceiling of the selected rooms.',
  children: (
    [
      ['ceilings.flat', 'Flat Ceiling'],
      ['ceilings.vaulted', 'Vaulted Ceiling'],
      ['ceilings.cathedral', 'Cathedral Ceiling'],
      ['ceilings.none', 'No Ceiling'],
    ] as [string, string][]
  ).map(([id, label], i) => commandTool(id, label, i)),
});
registerEditTool(commandTool('ceilings.tray', 'Make Tray Ceiling in Room', 231, { types: ['room'] }));
registerEditTool(commandTool('ceilings.coffered', 'Make Nested Tray Ceiling', 232, { types: ['room'] }));
registerEditTool(commandTool('estimating.room', 'Calculate Materials for Room', 240, { types: ['room'], multi: false }));
registerEditTool(commandTool('moldings.resetSelected', 'Reset Moldings to Default', 241, { types: ['room'] }));
registerEditTool(commandTool('cad.toWalls', 'CAD to Walls', 250, { types: ['cad', 'cad-import'] }));
registerEditTool({
  id: 'camera.openView',
  label: 'Open View',
  order: 260,
  types: ['camera'],
  multi: false,
  description: 'Open or activate the 3D view of this camera.',
  run: (app, refs) => {
    const btn = sectionsFor(app, refs[0])
      .flatMap((s) => s.fields)
      .find((f) => f.kind === 'button' && /^open view/i.test(f.label));
    if (btn && btn.kind === 'button') btn.run();
    else entityTypes.get('camera')?.open?.(app, refs[0].id);
  },
});
registerEditTool(commandTool('cameras.playPath', 'Walkthrough Along Path', 270, { types: ['walkpath'], multi: false }));

// Material Painter scoping modes (shown on the Edit Toolbar while the painter is active).
for (const [i, [id, label]] of (
  [
    ['materials.scope.component', 'Component'],
    ['materials.scope.object', 'Object'],
    ['materials.scope.room', 'Room'],
    ['materials.scope.floor', 'Floor'],
    ['materials.scope.plan', 'Plan'],
    ['materials.match', 'Only Replace the Clicked Material'],
  ] as [string, string][]
).entries()) {
  registerEditTool(commandTool(id, label, 400 + i, { noSelection: true, separator: i === 5, appliesTo: (app) => app.tool === 'paint' }));
}

// Tail (§4.2 rows 12-20).
registerEditTool({
  id: 'edit.layerProps',
  label: 'Object Layer Properties',
  order: 500,
  description: 'Show the layer of the selection in Active Layer Display Options.',
  run: (app) => app.ui.showPanel('layers'),
});
registerEditTool({
  id: 'edit.align',
  label: 'Align/Distribute Objects',
  order: 510,
  views: ['plan'],
  description: 'Line up the selected objects or space them evenly.',
  appliesTo: (_app, refs) => refs.length > 1 && refs.filter((r) => has(r, 'translate')).length > 1,
  children: (
    [
      ['edit.alignLeft', 'Align Left', 'left'],
      ['edit.alignRight', 'Align Right', 'right'],
      ['edit.alignTop', 'Align Top', 'top'],
      ['edit.alignBottom', 'Align Bottom', 'bottom'],
      ['edit.alignCenterH', 'Align Centers Horizontally', 'centerH'],
      ['edit.alignCenterV', 'Align Centers Vertically', 'centerV'],
      ['edit.distributeH', 'Distribute Horizontally', 'distH'],
      ['edit.distributeV', 'Distribute Vertically', 'distV'],
    ] as [string, string, Parameters<typeof alignRefs>[2]][]
  ).map(([id, label, how], i) => ({ id, label, order: i, run: (app: App, refs: EntityRef[]) => alignRefs(app, refs, how) })),
});
registerEditTool(commandTool('estimating.selection', 'Calculate Materials From Selection', 550));

// ---------------------------------------------------------------- wiring

/** Install the Copy/Paste press hook and click tracking once the editor exists. */
export function installEditTools(app: App): void {
  app.editor.pressHooks.unshift((a, e: ToolPointer, hit) => {
    if (copyMode === 'off' || !hit || !a.editor.isSelected(hit) || e.shift) return null;
    return () => copyDrag(a, e.p);
  });
  app.editor.canvas.addEventListener('pointerdown', (e) => {
    const r = app.editor.canvas.getBoundingClientRect();
    noteClick(app.editor.screenToPlan(e.clientX - r.left, e.clientY - r.top));
  }, true);
  // Drawing tools end any copy mode (Chief: the mode belongs to the selection).
  app.editor.onToolChange(() => {
    if (app.tool !== 'select' && copyMode !== 'off') setCopyMode('off');
  });
  app.editor.onSelectionChange(() => {
    if (!app.selection.length && copyMode !== 'off') setCopyMode('off');
  });
}

export { editTools, planVisible };
