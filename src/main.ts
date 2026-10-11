import './style.css';
import { PlanStore, PlanData, Opening, samplePlan, emptyPlan, wallDir, moveJoint, clampOpening } from './model';
import { PlanEditor, Tool } from './plan2d';
import { View3D } from './view3d';
import { formatLength, parseLength } from './units';
import { add, scale } from './geometry';

// ---------------------------------------------------------------- desktop bridge

interface DesktopApi {
  savePlan(text: string, suggestedPath: string | null, saveAs: boolean): Promise<string | null>;
  openPlan(): Promise<{ path: string; text: string } | null>;
  setTitle(title: string): Promise<void>;
}
const desktop = (window as unknown as { desktop?: DesktopApi }).desktop;

// ---------------------------------------------------------------- setup

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector<T>(sel)!;

const store = new PlanStore();
const workspace = $('#workspace');
const props = $('#props');
const editor = new PlanEditor($<HTMLCanvasElement>('#plan-canvas'), store, $('#length-entry'));
const view = new View3D($('#view-host'), store);

let filePath: string | null = null;
let savedRevision = 0;
type Layout = 'plan' | 'split' | '3d' | 'walk';
let layout: Layout = 'split';

editor.onStatus = (hint, coords) => {
  $('#status-hint').textContent = hint;
  $('#status-coords').textContent = coords;
};
editor.onSelectionChange = () => renderProps();
view.onWalkerMove = (p, heading) => {
  editor.cameraMarker = p ? { p, heading } : null;
  editor.requestDraw();
};
view.onLockChange = (locked) => {
  $('#walk-hint').hidden = locked || layout !== 'walk';
};

// ---------------------------------------------------------------- autosave & title

const AUTOSAVE_KEY = 'house-designer:autosave';

function loadInitial(): void {
  let data: PlanData | null = null;
  try {
    const raw = localStorage.getItem(AUTOSAVE_KEY);
    if (raw) data = JSON.parse(raw);
  } catch {
    data = null;
  }
  try {
    store.load(data ?? samplePlan());
  } catch {
    store.load(samplePlan());
  }
  savedRevision = store.revision;
}

let autosaveTimer = 0;
store.onChange(() => {
  window.clearTimeout(autosaveTimer);
  autosaveTimer = window.setTimeout(() => {
    try {
      localStorage.setItem(AUTOSAVE_KEY, JSON.stringify(store.data));
    } catch {
      // Storage full or unavailable; the explicit Save still works.
    }
  }, 400);
  updateTitle();
  renderProps();
});

function updateTitle(): void {
  const name = filePath ? filePath.split(/[\\/]/).pop()!.replace(/\.house$/i, '') : 'Untitled';
  const dirty = store.revision !== savedRevision ? ' •' : '';
  const title = `${name}${dirty} — Open 3D House Designer`;
  document.title = title;
  void desktop?.setTitle(title);
}

// ---------------------------------------------------------------- file actions

async function saveFile(saveAs = false): Promise<void> {
  const text = JSON.stringify(store.data, null, 1);
  if (desktop) {
    const saved = await desktop.savePlan(text, filePath, saveAs);
    if (!saved) return;
    filePath = saved;
  } else {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
    a.download = 'My House.house';
    a.click();
    URL.revokeObjectURL(a.href);
  }
  savedRevision = store.revision;
  updateTitle();
}

async function openFile(): Promise<void> {
  if (!confirmDiscard()) return;
  let result: { path: string | null; text: string } | null = null;
  if (desktop) {
    result = await desktop.openPlan();
  } else {
    result = await new Promise((resolve) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.accept = '.house,application/json';
      input.onchange = async () => {
        const f = input.files?.[0];
        resolve(f ? { path: null, text: await f.text() } : null);
      };
      input.click();
    });
  }
  if (!result) return;
  try {
    store.load(JSON.parse(result.text));
  } catch (err) {
    alert(`Couldn't open that file.\n\n${err instanceof Error ? err.message : String(err)}`);
    return;
  }
  filePath = result.path;
  afterLoad();
}

function confirmDiscard(): boolean {
  return store.revision === savedRevision || confirm('Discard unsaved changes to this plan?');
}

function newPlan(data: PlanData): void {
  if (!confirmDiscard()) return;
  store.load(data);
  filePath = null;
  afterLoad();
}

function afterLoad(): void {
  savedRevision = store.revision;
  editor.setSelection(null);
  editor.fitToPlan();
  view.frameHouse();
  updateTitle();
}

// ---------------------------------------------------------------- layout & tools

function setLayout(next: Layout): void {
  if (layout === 'walk' && next !== 'walk') view.stopWalk();
  layout = next;
  workspace.className = `view-${next}`;
  document.querySelectorAll<HTMLButtonElement>('[data-view]').forEach((b) => {
    b.classList.toggle('active', b.dataset.view === next);
  });
  const walkBtn = $<HTMLButtonElement>('[data-action="walk"]');
  walkBtn.textContent = next === 'walk' ? 'Exit walk-through' : 'Walk through';
  walkBtn.classList.toggle('active', next === 'walk');
  if (next === 'walk') {
    editor.finishChain();
    view.startWalk();
    $('#walk-hint').hidden = false;
  } else {
    $('#walk-hint').hidden = true;
  }
  // Let the layout settle before refitting the plan to its new size.
  requestAnimationFrame(() => requestAnimationFrame(() => editor.fitToPlan()));
}

function setTool(tool: Tool): void {
  if (layout === '3d' || layout === 'walk') setLayout('split');
  editor.setTool(tool);
  document.querySelectorAll<HTMLButtonElement>('[data-tool]').forEach((b) => {
    b.classList.toggle('active', b.dataset.tool === tool);
  });
  renderProps();
}

document.querySelectorAll<HTMLButtonElement>('[data-tool]').forEach((b) =>
  b.addEventListener('click', () => setTool(b.dataset.tool as Tool)),
);
document.querySelectorAll<HTMLButtonElement>('[data-view]').forEach((b) =>
  b.addEventListener('click', () => setLayout(b.dataset.view as Layout)),
);

const actions: Record<string, () => void> = {
  new: () => newPlan(emptyPlan()),
  open: () => void openFile(),
  save: () => void saveFile(),
  sample: () => newPlan(samplePlan()),
  undo: () => store.undo(),
  redo: () => store.redo(),
  walk: () => setLayout(layout === 'walk' ? 'split' : 'walk'),
};
document.querySelectorAll<HTMLButtonElement>('[data-action]').forEach((b) =>
  b.addEventListener('click', () => {
    actions[b.dataset.action!]?.();
    b.blur();
  }),
);
$('#walk-hint').addEventListener('click', () => view.lockPointer());

// ---------------------------------------------------------------- keyboard

function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable);
}

window.addEventListener('keydown', (e) => {
  if (isTyping(e)) return;
  if (layout === 'walk') {
    // Movement keys belong to the walker; Esc (once the mouse is released) leaves.
    if (e.key === 'Escape') setLayout('split');
    return;
  }
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl) {
    const k = e.key.toLowerCase();
    const map: Record<string, () => void> = {
      z: () => (e.shiftKey ? store.redo() : store.undo()),
      y: () => store.redo(),
      s: () => void saveFile(e.shiftKey),
      o: () => void openFile(),
      n: () => newPlan(emptyPlan()),
    };
    if (map[k]) {
      e.preventDefault();
      map[k]();
    }
    return;
  }
  if (editor.handleKey(e)) {
    e.preventDefault();
    return;
  }
  const shortcuts: Record<string, () => void> = {
    v: () => setTool('select'),
    w: () => setTool('wall'),
    d: () => setTool('door'),
    n: () => setTool('window'),
    '1': () => setLayout('plan'),
    '2': () => setLayout('split'),
    '3': () => setLayout('3d'),
    '4': () => setLayout('walk'),
  };
  const fn = shortcuts[e.key.toLowerCase()];
  if (fn) {
    e.preventDefault();
    fn();
  }
});
window.addEventListener('keyup', (e) => {
  if (!isTyping(e)) editor.handleKey(e);
});
window.addEventListener('beforeunload', () => {
  // Flush the autosave so the latest edit survives closing the window.
  try {
    localStorage.setItem(AUTOSAVE_KEY, JSON.stringify(store.data));
  } catch {
    // Storage unavailable; nothing more to do.
  }
});

// ---------------------------------------------------------------- properties panel

interface Field {
  label: string;
  value: number;
  min?: number;
  apply: (v: number) => void;
}

function renderProps(): void {
  const sel = editor.selection;
  props.innerHTML = '';
  const fields: Field[] = [];
  let title = '';
  const buttons: { label: string; onClick: () => void; danger?: boolean }[] = [];

  if (sel?.type === 'wall') {
    const w = store.wall(sel.id);
    if (!w) return hideProps();
    title = 'Wall';
    fields.push(
      {
        label: 'Length',
        value: Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y),
        min: 1,
        apply: (v) =>
          store.commit((d) => {
            const ww = d.walls.find((x) => x.id === w.id)!;
            moveJoint(d, ww.b, add(ww.a, scale(wallDir(ww), v)));
          }),
      },
      {
        label: 'Thickness',
        value: w.thickness,
        min: 1,
        apply: (v) => store.commit((d) => void (d.walls.find((x) => x.id === w.id)!.thickness = v)),
      },
      {
        label: 'Height',
        value: w.height,
        min: 12,
        apply: (v) => store.commit((d) => void (d.walls.find((x) => x.id === w.id)!.height = v)),
      },
    );
    buttons.push({ label: 'Delete wall', danger: true, onClick: () => editor.deleteSelection() });
  } else if (sel?.type === 'opening') {
    const o = store.opening(sel.id);
    if (!o) return hideProps();
    title = o.kind === 'door' ? 'Door' : 'Window';
    const edit = (fn: (oo: Opening) => void) =>
      store.commit((d) => {
        const oo = d.openings.find((x) => x.id === o.id)!;
        fn(oo);
        clampOpening(d.walls.find((x) => x.id === oo.wallId)!, oo);
      });
    fields.push(
      { label: 'Width', value: o.width, min: 6, apply: (v) => edit((oo) => (oo.width = v)) },
      { label: 'Height', value: o.height, min: 6, apply: (v) => edit((oo) => (oo.height = v)) },
    );
    if (o.kind === 'window') {
      fields.push({ label: 'Sill height', value: o.sill, min: 0, apply: (v) => edit((oo) => (oo.sill = v)) });
    } else {
      buttons.push(
        { label: 'Flip hinge side (F)', onClick: () => editor.flipSelectedDoor(false) },
        { label: 'Flip swing (Shift+F)', onClick: () => editor.flipSelectedDoor(true) },
      );
    }
    buttons.push({ label: `Delete ${title.toLowerCase()}`, danger: true, onClick: () => editor.deleteSelection() });
  } else if (editor.tool === 'wall') {
    title = 'New walls';
    fields.push(
      { label: 'Thickness', value: editor.wallThickness, min: 1, apply: (v) => (editor.wallThickness = v) },
      { label: 'Height', value: editor.wallHeight, min: 12, apply: (v) => (editor.wallHeight = v) },
    );
  } else {
    return hideProps();
  }

  props.hidden = false;
  const h = document.createElement('h3');
  h.textContent = title;
  props.appendChild(h);
  for (const f of fields) {
    const row = document.createElement('label');
    row.className = 'field';
    const span = document.createElement('span');
    span.textContent = f.label;
    const input = document.createElement('input');
    input.value = formatLength(f.value);
    input.spellcheck = false;
    const commit = (): void => {
      const v = parseLength(input.value);
      if (v === null || v < (f.min ?? 0)) {
        input.value = formatLength(f.value);
        input.classList.add('invalid');
        setTimeout(() => input.classList.remove('invalid'), 600);
        return;
      }
      if (Math.abs(v - f.value) > 1e-6) f.apply(v);
      if (sel === null) renderProps();
    };
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        commit();
        input.blur();
      } else if (e.key === 'Escape') {
        input.value = formatLength(f.value);
        input.blur();
      }
      e.stopPropagation();
    });
    input.addEventListener('change', commit);
    row.append(span, input);
    props.appendChild(row);
  }
  for (const b of buttons) {
    const btn = document.createElement('button');
    btn.textContent = b.label;
    if (b.danger) btn.className = 'danger';
    btn.addEventListener('click', b.onClick);
    props.appendChild(btn);
  }
}

function hideProps(): void {
  props.hidden = true;
  props.innerHTML = '';
}

// ---------------------------------------------------------------- go

loadInitial();
setTool('select');
setLayout('split');
updateTitle();
requestAnimationFrame(() => view.frameHouse());

// Debug handle for inspecting the app from the dev tools.
if (import.meta.env.DEV) Object.assign(window, { __app: { store, editor, view } });
