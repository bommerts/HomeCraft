import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import { archiveDirName, archiveFileName, datedArchives, planArgFromArgv, readAutosaves, readPlanFile, restoreBounds, safeKey, saveAutosaveIndex, savePlanFile, writeFileAtomic } from '../../../electron/file-utils.cjs';
import type { App } from '../app';
import { PlanSaves } from '../files';
import { emptyPlan, PlanStore } from '../model';
import { autosaveDue, AutosaveManager, LIVE_MS, LocalAutosaveBackend, recoverable, type KeyValueStore } from './autosave';

class MemStore implements KeyValueStore {
  readonly map = new Map<string, string>();
  limit = Infinity;
  getItem(k: string): string | null {
    return this.map.get(k) ?? null;
  }
  setItem(k: string, v: string): void {
    const used = [...this.map.entries()].reduce((n, [kk, vv]) => n + (kk === k ? 0 : vv.length), 0);
    if (used + v.length > this.limit) {
      const e = new Error('The quota has been exceeded.');
      e.name = 'QuotaExceededError';
      throw e;
    }
    this.map.set(k, v);
  }
  removeItem(k: string): void {
    this.map.delete(k);
  }
}

describe('Auto Save timing', () => {
  const base = { enabled: true, dirty: true, changedSinceLast: true, now: 1_000_000, lastWrite: 0, minutes: 10, reason: 'tick' as const };
  it('writes every N minutes while there are unsaved changes', () => {
    expect(autosaveDue({ ...base, now: 9 * 60_000, lastWrite: 0 })).toBe(false);
    expect(autosaveDue({ ...base, now: 10 * 60_000, lastWrite: 0 })).toBe(true);
  });
  it('never writes a clean, unchanged or disabled plan', () => {
    expect(autosaveDue({ ...base, dirty: false })).toBe(false);
    expect(autosaveDue({ ...base, changedSinceLast: false })).toBe(false);
    expect(autosaveDue({ ...base, enabled: false })).toBe(false);
  });
  it('writes at once when the program loses focus (at most every 15 s)', () => {
    expect(autosaveDue({ ...base, reason: 'blur', now: 20_000, lastWrite: 10_000 })).toBe(false);
    expect(autosaveDue({ ...base, reason: 'blur', now: 30_000, lastWrite: 10_000 })).toBe(true);
  });
});

describe('document saves', () => {
  function setup() {
    const store = new PlanStore();
    store.load(emptyPlan());
    const saves = new PlanSaves(store);
    saves.reset();
    const backend = new LocalAutosaveBackend(new MemStore());
    const host = {
      app: { store, prefs: { get: (k: string) => k === 'autosave' } } as unknown as App,
      get dirty() { return saves.dirty; },
      filePath: 'A.house',
      displayName: () => 'A',
    };
    const recovery = new AutosaveManager(host, backend);
    const requests: { name: string; path: string; finish: (path: string | null) => void }[] = [];
    const save = () => saves.save(
      (text) => new Promise((finish) => requests.push({ name: JSON.parse(text).levels[0].name, path: host.filePath, finish })),
      (path) => {
        host.filePath = path;
        return recovery.saved();
      },
    );
    const edit = (name: string) => store.commit((d) => (d.levels[0].name = name));
    return { store, saves, backend, host, recovery, save, requests, edit };
  }

  it('queues overlapping saves and uses the completed Save As destination', async () => {
    const { saves, requests, edit, save } = setup();
    edit('First');
    const first = save();
    edit('Second');
    const second = save();
    expect(requests).toHaveLength(1);
    requests[0].finish('B.house');
    expect(await first).toBe(false);
    expect(requests[1]).toMatchObject({ name: 'Second', path: 'B.house' });
    requests[1].finish('B.house');
    expect(await second).toBe(true);
    expect(saves.dirty).toBe(false);
  });

  it('rejects old save results and queued requests after a document switch', async () => {
    const { saves, store, requests, host, recovery, backend, save } = setup();
    const first = save();
    const second = save();
    store.load(emptyPlan());
    saves.reset(true);
    host.filePath = 'B.house';
    recovery.newDocument();
    await recovery.writeNow();
    requests[0].finish('A.house');
    expect(await first).toBe(false);
    expect(await second).toBe(false);
    expect(requests).toHaveLength(1);
    expect(host.filePath).toBe('B.house');
    expect(await backend.read(recovery.key)).toBeTruthy();
    expect(saves.dirty).toBe(true);
  });

  it('keeps edits made during a save, protects them in Auto Save and prevents replacement', async () => {
    const { saves, requests, edit, recovery, backend, save } = setup();
    edit('First');
    const replace = saves.approveReplacement(save);
    edit('Second');
    requests[0].finish('A.house');
    expect(await replace).toBeNull();
    expect(saves.dirty).toBe(true);
    expect(JSON.parse((await backend.read(recovery.key))!).levels[0].name).toBe('Second');
    const next = save();
    requests[1].finish('A.house');
    expect(await next).toBe(true);
    expect(await backend.read(recovery.key)).toBeNull();
  });

  it('does not allow a slow open to replace edits made after consent', async () => {
    const { saves, edit } = setup();
    const revision = await saves.approveReplacement(async () => true);
    expect(revision).not.toBeNull();
    edit('Changed while reading');
    expect(saves.canReplace(revision!)).toBe(false);
  });

  it('never writes a floating paste or an open specification dialog', async () => {
    const { store, save, saves, requests, edit } = setup();
    store.beginPreview();
    store.preview((d) => (d.levels[0].name = 'Preview'));
    expect(await save()).toBe(false);
    store.cancelPreview();
    store.beginTransaction();
    edit('Dialog');
    expect(await save()).toBe(false);
    store.rollbackTransaction();
    expect(requests).toHaveLength(0);
    expect(saves.dirty).toBe(false);
  });

  it('tracks saved states through undo, redo, no-ops and edits outside history', async () => {
    const { store, save, saves, requests, edit } = setup();
    edit('One');
    store.undo();
    expect(saves.dirty).toBe(false);
    store.redo();
    const pending = save();
    requests[0].finish('A.house');
    expect(await pending).toBe(true);
    edit('One');
    store.beginPreview();
    store.endPreview();
    expect(saves.dirty).toBe(false);
    store.undo();
    expect(saves.dirty).toBe(true);
    store.redo();
    expect(saves.dirty).toBe(false);
    store.mutateWithoutHistory((d) => (d.layers3d.walls = false));
    store.undo();
    store.redo();
    expect(saves.dirty).toBe(true);
  });

  it('auto saves imported plans even before their first edit', async () => {
    const { saves, recovery, backend } = setup();
    saves.reset(true);
    recovery.newDocument();
    const clock = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 1_000_000);
    try {
      await recovery.maybeWrite('tick');
      expect(await backend.read(recovery.key)).toBeTruthy();
    } finally {
      clock.mockRestore();
    }
  });
});

describe('browser Auto Save storage', () => {
  it('keeps one entry per document, so two tabs never overwrite each other', async () => {
    const ls = new MemStore();
    let now = 1000;
    const b = new LocalAutosaveBackend(ls, () => now);
    await b.write({ key: 'doc-a', session: 's1', name: 'A', path: null, text: '{"a":1}' });
    await b.write({ key: 'doc-b', session: 's2', name: 'B', path: '/x/B.house', text: '{"b":2}' });
    expect((await b.list()).map((e) => e.key).sort()).toEqual(['doc-a', 'doc-b']);
    expect(await b.read('doc-a')).toBe('{"a":1}');
    // Both tabs are alive: nothing to recover from a third tab.
    expect(recoverable(await b.list(), 's3')).toEqual([]);
    // Tab 1 stopped beating: its entry is recoverable, not by itself.
    now += LIVE_MS + 1;
    b.heartbeat('s2');
    const left = recoverable(await b.list(), 's3');
    expect(left.map((e) => e.key)).toEqual(['doc-a']);
    // A session never recovers its own entries.
    expect(recoverable(await b.list(), 's1')).toEqual([]);
  });

  it('a tab that closes normally releases its entries, marked closed (not offered at start-up)', async () => {
    const ls = new MemStore();
    const b = new LocalAutosaveBackend(ls, () => 5000);
    await b.write({ key: 'doc-a', session: 's1', name: 'A', path: null, text: '{}' });
    expect(recoverable(await b.list(), 's9')).toEqual([]);
    b.release('s1');
    const [e] = recoverable(await b.list(), 's9');
    expect(e).toMatchObject({ key: 'doc-a', closed: true });
    // Recovering it makes it a live document's entry again.
    await b.claim('doc-a', 's9');
    expect((await b.list())[0].closed).toBeUndefined();
  });

  it('claims, removes, and moves the old single autosave into an entry', async () => {
    const ls = new MemStore();
    ls.setItem('house-designer:autosave', '{"walls":[]}');
    ls.setItem('house-designer:autosave-meta', JSON.stringify({ path: null, name: 'Cabin.house', clean: false }));
    const b = new LocalAutosaveBackend(ls, () => 10);
    expect(ls.getItem('house-designer:autosave')).toBeNull();
    const [legacy] = recoverable(await b.list(), 'me');
    expect(legacy).toMatchObject({ key: 'legacy', name: 'Cabin' });
    await b.claim('legacy', 'me');
    expect(recoverable(await b.list(), 'me')).toEqual([]);
    await b.remove('legacy');
    expect(await b.list()).toEqual([]);
    expect(await b.read('legacy')).toBeNull();
  });

  it('evicts the oldest finished entries when storage is full, else reports the failure', async () => {
    const ls = new MemStore();
    let now = 0;
    const b = new LocalAutosaveBackend(ls, () => now);
    await b.write({ key: 'old', session: 'gone', name: 'Old', path: null, text: 'x'.repeat(400) });
    now = LIVE_MS * 2;
    ls.limit = 900;
    await b.write({ key: 'new', session: 'me', name: 'New', path: null, text: 'y'.repeat(400) });
    expect((await b.list()).map((e) => e.key)).toEqual(['new']);
    await expect(b.write({ key: 'big', session: 'me', name: 'Big', path: null, text: 'z'.repeat(2000) })).rejects.toThrow(/quota/i);
  });
});

describe('desktop file helpers', () => {
  it("names archive files like Chief's Auto Archive", () => {
    const d = new Date(2026, 0, 15, 13, 5);
    expect(archiveFileName('C:/plans/Jones.house', 'previous', d)).toBe('Jones.house');
    expect(archiveFileName('C:/plans/Jones.house', 'daily', d)).toBe('Jones_2026_1_15.house');
    expect(archiveFileName('C:/plans/Jones.house', 'hourly', d)).toBe('Jones_2026_1_15_13.house');
  });

  it('gives each plan file its own archive folder', () => {
    const a = archiveDirName('/a/House.house');
    const b = archiveDirName('/b/House.house');
    expect(a).toMatch(/^House_[0-9a-f]{8}$/);
    expect(a).not.toBe(b);
    expect(safeKey('doc-1/../x')).toBe('doc-1_x');
  });

  it('finds the plan on a command line', () => {
    expect(planArgFromArgv(['electron.exe', 'main.cjs', '--flag', 'My Plan.house'], '/home/me')).toBe(path.resolve('/home/me', 'My Plan.house'));
    expect(planArgFromArgv(['app.exe', '--flag', 'My Drawing.PLAN'], '/home/me')).toBe(path.resolve('/home/me', 'My Drawing.PLAN'));
    expect(planArgFromArgv(['app.exe', '--argument=sample.plan', 'photo.png'], '/x')).toBeNull();
    expect(planArgFromArgv(['app.exe', '--squirrel-firstrun'], '/x')).toBeNull();
  });

  it('preserves binary Chief files and decodes native plans as text', async () => {
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-open-'));
    try {
      const native = path.join(dir, 'sample.house');
      const chief = path.join(dir, 'sample.PLAN');
      const bytes = Buffer.from([1, 202, 0, 255, 65, 0]);
      await fs.writeFile(chief, bytes);
      await fs.writeFile(native, '{"walls":[]}');
      expect(await readPlanFile(fs, chief)).toEqual({ path: chief, data: bytes });
      expect(await readPlanFile(fs, native)).toEqual({ path: native, text: '{"walls":[]}' });
    } finally {
      await fs.rm(dir, { recursive: true, force: true });
    }
  });

  it('restores a window placement only while it is on a display', () => {
    const displays = [{ x: 0, y: 0, width: 1920, height: 1040 }];
    expect(restoreBounds({ x: 100, y: 50, width: 1400, height: 900, maximized: true }, displays)).toEqual({ x: 100, y: 50, width: 1400, height: 900, maximized: true });
    expect(restoreBounds({ x: 3000, y: 50, width: 1400, height: 900 }, displays)).toBeNull();
    expect(restoreBounds({ x: 0, y: 0, width: 200, height: 100 }, displays)).toBeNull();
    expect(restoreBounds(null, displays)).toBeNull();
  });

  it('replaces a file atomically', async () => {
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-atomic-'));
    try {
      const f = path.join(dir, 'plan.house');
      await fs.writeFile(f, 'old');
      await writeFileAtomic(fs, f, 'new text');
      expect(await fs.readFile(f, 'utf8')).toBe('new text');
      expect(await fs.readdir(dir)).toEqual(['plan.house']);
      // A failed write leaves the original and no temporary file.
      await expect(writeFileAtomic(fs, path.join(dir, 'missing', 'x.house'), 'x')).rejects.toThrow();
      expect(await fs.readdir(dir)).toEqual(['plan.house']);
    } finally {
      await fs.rm(dir, { recursive: true, force: true });
    }
  });

  it('reports an index write failure and finds the completed save alongside valid older entries', async () => {
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-recover-'));
    try {
      const first = 'doc-first_auto_save.house';
      const next = 'doc-next_auto_save.house';
      await fs.writeFile(path.join(dir, first), '{}');
      const index = await readAutosaves(fs, dir);
      Object.assign(index.get('doc-first')!, { name: 'House', path: 'House.house' });
      await saveAutosaveIndex(fs, dir, index);
      await writeFileAtomic(fs, path.join(dir, next), 'newer plan');
      const blocked = { ...fs, rename: async () => { throw new Error('index unavailable'); } };
      await expect(saveAutosaveIndex(blocked, dir, await readAutosaves(fs, dir))).rejects.toThrow('index unavailable');
      const recovered = await readAutosaves(fs, dir);
      expect(recovered.get('doc-first')).toMatchObject({ name: 'House', path: 'House.house' });
      expect(recovered.get('doc-next')).toMatchObject({ file: next, path: null, size: 10 });
      expect(recoverable([...recovered.values()], 'new-session')).toHaveLength(2);
      await saveAutosaveIndex(fs, dir, recovered);
      expect(JSON.parse(await fs.readFile(path.join(dir, 'index.json'), 'utf8'))).toHaveLength(2);
      await fs.rm(path.join(dir, first));
      expect((await readAutosaves(fs, dir)).has('doc-first')).toBe(false);
    } finally {
      await fs.rm(dir, { recursive: true, force: true });
    }
  });

  it('recovers only completed autosaves when the index is missing or damaged', async () => {
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-damaged-'));
    try {
      await fs.writeFile(path.join(dir, 'doc-42_auto_save.house'), '{}');
      await fs.writeFile(path.join(dir, 'unrelated.house'), '{}');
      await fs.writeFile(path.join(dir, '.index.json.1.abc.1.tmp'), 'partial');
      await fs.writeFile(path.join(dir, '.unrelated.tmp'), 'other');
      for (const data of [null, '[bad json', '[{"key":"doc-42","file":"../other.house","path":"wrong.house"}]']) {
        if (data) await fs.writeFile(path.join(dir, 'index.json'), data);
        const index = await readAutosaves(fs, dir);
        expect([...index.keys()]).toEqual(['doc-42']);
        expect(index.get('doc-42')).toMatchObject({ file: 'doc-42_auto_save.house', path: null });
      }
      expect(await fs.readdir(dir)).not.toContain('.index.json.1.abc.1.tmp');
      expect(await fs.readdir(dir)).toContain('.unrelated.tmp');
    } finally {
      await fs.rm(dir, { recursive: true, force: true });
    }
  });

  it('bounds dated backups for the same plan across modes and preserves other files and the newest copy', async () => {
    const root = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-history-'));
    try {
      const file = path.join(root, 'A (1).house');
      const dir = path.join(root, 'Archives');
      await fs.writeFile(file, 'a');
      await savePlanFile(fs, file, 'b', dir, 'previous', 2);
      await savePlanFile(fs, file, 'c', dir, 'daily', 2, new Date(2026, 0, 1));
      await fs.utimes(path.join(dir, 'A (1)_2026_1_1.house'), 1, 1);
      await savePlanFile(fs, file, 'd', dir, 'hourly', 2, new Date(2026, 0, 2, 12));
      const untouched = ['B_2026_1_1.house', 'A (1)_2026_2_31.house', 'A (1)_notes.house'];
      for (const name of untouched) await fs.writeFile(path.join(dir, name), 'keep');
      await savePlanFile(fs, file, 'e', dir, 'hourly', 2, new Date(2026, 0, 2, 13));
      expect((await datedArchives(fs, dir, file)).sort()).toEqual(['A (1)_2026_1_2_12.house', 'A (1)_2026_1_2_13.house']);
      await savePlanFile(fs, file, 'f', dir, 'hourly', 1, new Date(2026, 0, 2, 13));
      expect(await datedArchives(fs, dir, file)).toEqual(['A (1)_2026_1_2_13.house']);
      expect(await fs.readFile(path.join(dir, 'A (1)_2026_1_2_13.house'), 'utf8')).toBe('e');
      expect(await fs.readFile(path.join(dir, 'A (1).house'), 'utf8')).toBe('a');
      for (const name of untouched) expect(await fs.readFile(path.join(dir, name), 'utf8')).toBe('keep');
    } finally {
      await fs.rm(root, { recursive: true, force: true });
    }
  });

  it('keeps the old plan and backup if the new plan cannot be written', async () => {
    const root = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-failed-'));
    try {
      const file = path.join(root, 'A.house');
      const dir = path.join(root, 'Archives');
      await fs.writeFile(file, 'a');
      await savePlanFile(fs, file, 'b', dir, 'previous');
      const blocked = { ...fs, rename: async () => { throw new Error('cannot replace'); } };
      await expect(savePlanFile(blocked, file, 'c', dir, 'previous')).rejects.toThrow('cannot replace');
      expect(await fs.readFile(file, 'utf8')).toBe('b');
      expect(await fs.readFile(path.join(dir, 'A.house'), 'utf8')).toBe('a');
      expect(await fs.readdir(dir)).toEqual(['A.house']);
    } finally {
      await fs.rm(root, { recursive: true, force: true });
    }
  });

  it('refuses to overwrite a Chief Architect plan through Save As, even when archives are off', async () => {
    const root = await fs.mkdtemp(path.join(os.tmpdir(), 'o3hd-import-'));
    try {
      const file = path.join(root, 'Original.PLAN');
      const bytes = Uint8Array.of(1, 202, 255);
      await fs.writeFile(file, bytes);
      await expect(savePlanFile(fs, file, '{}', root, 'off')).rejects.toThrow(/choose a \.house filename/i);
      expect(new Uint8Array(await fs.readFile(file))).toEqual(bytes);
    } finally {
      await fs.rm(root, { recursive: true, force: true });
    }
  });
});
