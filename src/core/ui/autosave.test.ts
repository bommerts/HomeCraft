import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { archiveDirName, archiveFileName, planArgFromArgv, restoreBounds, safeKey, writeFileAtomic } from '../../../electron/file-utils.cjs';
import { autosaveDue, LIVE_MS, LocalAutosaveBackend, recoverable, type KeyValueStore } from './autosave';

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
    expect(planArgFromArgv(['app.exe', '--squirrel-firstrun'], '/x')).toBeNull();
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
});
