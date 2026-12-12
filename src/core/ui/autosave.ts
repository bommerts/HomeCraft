// Auto Save, Auto Archive and recovery (Chief's File Management [M p.74-75,
// 134-135]; docs/UI-REFERENCE.md §1.7).
//
// - Every open document has its own Auto Save entry, keyed by a document key
//   (a new one per New/Open), so several browser tabs or windows never
//   overwrite each other's recovery data.
// - Auto Save runs every N minutes while the plan has unsaved changes
//   (Preferences > File Management > Auto Save, default 10), and when the
//   program loses focus. A failed write is reported once per document.
// - Desktop: entries are files under userData/Archives/AutoSave (electron/
//   main.cjs). Browser: localStorage, an index plus one key per document,
//   oldest stale entries evicted when storage is full.
// - Saving removes the document's entry; so does choosing Don't Save. Work
//   left behind by a crash (or a closed browser tab) is offered at start-up
//   and from File > Manage Auto Archives.
//
// Auto Archive Files (Previous Save / Daily / Hourly) is applied by the
// desktop save itself (main.cjs copies the replaced file into the plan's
// Archive folder).

import type { App } from '../app';
import { registerPrefsSection } from '../registry';
import { dialogButton, openFrame } from './dialog';

export interface AutosaveEntry {
  key: string;
  /** Page-load session that wrote it. */
  session: string;
  name: string;
  path: string | null;
  /** When it was written (ms). */
  time: number;
  /** Bytes of plan text. */
  size: number;
  /** The program/tab that wrote it is still running (not recoverable from here). */
  live?: boolean;
  /** Its program/tab closed normally: listed in Manage Auto Archives, not offered at start-up. */
  closed?: boolean;
}

export interface AutosaveWrite {
  key: string;
  session: string;
  name: string;
  path: string | null;
  text: string;
}

export interface AutosaveBackend {
  write(e: AutosaveWrite): Promise<void>;
  list(): Promise<AutosaveEntry[]>;
  read(key: string): Promise<string | null>;
  remove(key: string): Promise<void>;
  /** The entry now belongs to this session (after recovering it). */
  claim(key: string, session: string): Promise<void>;
  /** Keep this session's entries marked live (browser heartbeat). */
  heartbeat?(session: string): void;
}

/** What electron/preload.cjs exposes for Auto Save and archives (see DesktopDocs in main.ts). */
export interface DesktopAutosaveApi {
  write(e: AutosaveWrite): Promise<boolean>;
  list(): Promise<AutosaveEntry[]>;
  read(key: string): Promise<string | null>;
  remove(key: string): Promise<boolean>;
  claim(key: string, session: string): Promise<boolean>;
}

// ---------------------------------------------------------------------------
// Preferences

export const AUTOSAVE_MINUTES_DEFAULT = 10;
export type ArchiveMode = 'previous' | 'daily' | 'hourly' | 'off';
export const ARCHIVE_MAX_DEFAULT = 30;

export function archiveMax(app: Pick<App, 'prefs'>): number {
  const max = Number(app.prefs.get('autoArchiveMax'));
  return Number.isFinite(max) && max >= 1 ? Math.min(999, Math.round(max)) : ARCHIVE_MAX_DEFAULT;
}

export function autosaveMinutes(app: Pick<App, 'prefs'>): number {
  const v = Number(app.prefs.get('autosaveMinutes'));
  return Number.isFinite(v) && v >= 1 ? Math.min(120, Math.round(v)) : AUTOSAVE_MINUTES_DEFAULT;
}

export function archiveMode(app: Pick<App, 'prefs'>): ArchiveMode {
  const v = app.prefs.get('autoArchive');
  return v === 'daily' || v === 'hourly' || v === 'off' ? v : 'previous';
}

/** Should an Auto Save be written now? (pure: the interval rule) */
export function autosaveDue(o: { enabled: boolean; dirty: boolean; changedSinceLast: boolean; now: number; lastWrite: number; minutes: number; reason: 'tick' | 'blur' }): boolean {
  if (!o.enabled || !o.dirty || !o.changedSinceLast) return false;
  // Losing focus writes at once (but not more than every 15 s); the timer writes every N minutes.
  if (o.reason === 'blur') return o.now - o.lastWrite >= 15_000;
  return o.now - o.lastWrite >= o.minutes * 60_000;
}

/** Entries another, finished session left behind (newest first). */
export function recoverable(entries: AutosaveEntry[], session: string): AutosaveEntry[] {
  return entries.filter((e) => e.session !== session && !e.live).sort((a, b) => b.time - a.time);
}

export function newDocKey(): string {
  return `doc-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

// ---------------------------------------------------------------------------
// Browser storage

const INDEX_KEY = 'house-designer:autosave-index';
const DATA_PREFIX = 'house-designer:autosave:';
const LEGACY_KEY = 'house-designer:autosave';
const LEGACY_META_KEY = 'house-designer:autosave-meta';
/** A tab whose heartbeat is older than this has closed or crashed. */
export const LIVE_MS = 150_000;
const MAX_ENTRIES = 8;

interface StoredEntry extends AutosaveEntry {
  /** Last heartbeat of the writing tab. */
  alive: number;
}

export interface KeyValueStore {
  getItem(k: string): string | null;
  setItem(k: string, v: string): void;
  removeItem(k: string): void;
}

export class LocalAutosaveBackend implements AutosaveBackend {
  constructor(
    private readonly ls: KeyValueStore,
    private readonly now: () => number = () => Date.now(),
  ) {
    this.migrateLegacy();
  }

  private index(): StoredEntry[] {
    try {
      const raw = this.ls.getItem(INDEX_KEY);
      const list = raw ? (JSON.parse(raw) as StoredEntry[]) : [];
      return Array.isArray(list) ? list.filter((e) => e && typeof e.key === 'string') : [];
    } catch {
      return [];
    }
  }

  private saveIndex(list: StoredEntry[]): void {
    this.ls.setItem(INDEX_KEY, JSON.stringify(list));
  }

  /** The single autosave of earlier versions becomes one recoverable entry. */
  private migrateLegacy(): void {
    try {
      const text = this.ls.getItem(LEGACY_KEY);
      if (!text) return;
      let meta: { path?: string | null; name?: string | null } = {};
      try {
        meta = JSON.parse(this.ls.getItem(LEGACY_META_KEY) ?? '{}') as typeof meta;
      } catch {
        meta = {};
      }
      const name = meta.name ?? (meta.path ? meta.path.split(/[\\/]/).pop()! : 'Untitled');
      const list = this.index().filter((e) => e.key !== 'legacy');
      this.ls.setItem(DATA_PREFIX + 'legacy', text);
      list.push({ key: 'legacy', session: 'legacy', name: name.replace(/\.(house|json)$/i, ''), path: meta.path ?? null, time: this.now(), size: text.length, alive: 0 });
      this.saveIndex(list);
      this.ls.removeItem(LEGACY_KEY);
      this.ls.removeItem(LEGACY_META_KEY);
    } catch {
      // storage unavailable
    }
  }

  async write(e: AutosaveWrite): Promise<void> {
    const now = this.now();
    const entry: StoredEntry = { key: e.key, session: e.session, name: e.name, path: e.path, time: now, size: e.text.length, alive: now };
    const hadKey = this.index().some((x) => x.key === e.key);
    const put = (): void => {
      this.ls.setItem(DATA_PREFIX + e.key, e.text);
      try {
        const list = this.index().filter((x) => x.key !== e.key);
        list.push(entry);
        this.saveIndex(list);
      } catch (err) {
        if (!hadKey) {
          try {
            this.ls.removeItem(DATA_PREFIX + e.key);
          } catch {
            // ignore
          }
        }
        throw err;
      }
    };
    try {
      put();
    } catch (err) {
      // Storage full: drop the oldest entries of finished sessions, then try once more.
      const stale = this.index()
        .filter((x) => x.key !== e.key && now - x.alive > LIVE_MS)
        .sort((a, b) => a.time - b.time);
      if (!stale.length) throw err;
      for (const x of stale) {
        this.ls.removeItem(DATA_PREFIX + x.key);
        this.saveIndex(this.index().filter((y) => y.key !== x.key));
        try {
          put();
          return;
        } catch {
          // keep evicting
        }
      }
      throw err;
    }
    this.trim();
  }

  /** Keep at most MAX_ENTRIES (the oldest finished ones go first). */
  private trim(): void {
    const list = this.index();
    if (list.length <= MAX_ENTRIES) return;
    const now = this.now();
    const drop = list
      .filter((x) => now - x.alive > LIVE_MS)
      .sort((a, b) => a.time - b.time)
      .slice(0, list.length - MAX_ENTRIES);
    for (const x of drop) this.ls.removeItem(DATA_PREFIX + x.key);
    const gone = new Set(drop.map((x) => x.key));
    this.saveIndex(list.filter((x) => !gone.has(x.key)));
  }

  async list(): Promise<AutosaveEntry[]> {
    const now = this.now();
    return this.index().map(({ alive, ...e }) => ({ ...e, live: alive > 0 && now - alive < LIVE_MS }));
  }

  async read(key: string): Promise<string | null> {
    try {
      return this.ls.getItem(DATA_PREFIX + key);
    } catch {
      return null;
    }
  }

  async remove(key: string): Promise<void> {
    try {
      this.ls.removeItem(DATA_PREFIX + key);
      this.saveIndex(this.index().filter((x) => x.key !== key));
    } catch {
      // ignore
    }
  }

  async claim(key: string, session: string): Promise<void> {
    try {
      const now = this.now();
      this.saveIndex(this.index().map((x) => (x.key === key ? { ...x, session, alive: now, closed: undefined } : x)));
    } catch {
      // ignore
    }
  }

  heartbeat(session: string): void {
    this.markAlive(session, this.now());
  }

  /**
   * The tab closed normally (the user answered the browser's Leave question):
   * its entries stay available from File > Manage Auto Archives, but, like
   * Chief after a normal shutdown, are not offered at the next start.
   */
  release(session: string): void {
    this.markAlive(session, 0, true);
  }

  private markAlive(session: string, alive: number, closed = false): void {
    try {
      const list = this.index();
      if (!list.some((x) => x.session === session)) return;
      this.saveIndex(list.map((x) => (x.session === session ? { ...x, alive, ...(closed ? { closed: true } : {}) } : x)));
    } catch {
      // ignore
    }
  }
}

export class DesktopAutosaveBackend implements AutosaveBackend {
  constructor(private readonly api: DesktopAutosaveApi) {}
  async write(e: AutosaveWrite): Promise<void> {
    await this.api.write(e);
  }
  list(): Promise<AutosaveEntry[]> {
    return this.api.list();
  }
  read(key: string): Promise<string | null> {
    return this.api.read(key);
  }
  async remove(key: string): Promise<void> {
    await this.api.remove(key);
  }
  async claim(key: string, session: string): Promise<void> {
    await this.api.claim(key, session);
  }
}

// ---------------------------------------------------------------------------
// The manager

export interface AutosaveHost {
  readonly app: App;
  readonly dirty: boolean;
  readonly filePath: string | null;
  displayName(): string;
}

export class AutosaveManager {
  readonly session = `s-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
  key = newDocKey();
  private lastRevision: number;
  private lastWrite: number;
  private failed = false;
  private writing: Promise<void> | null = null;
  private timer = 0;
  private listenersBound = false;
  /** Invalidate stale writes without retaining every document key ever used. */
  private generation = 0;

  constructor(
    private readonly host: AutosaveHost,
    readonly backend: AutosaveBackend,
  ) {
    this.lastRevision = host.app.store.revision;
    this.lastWrite = Date.now();
  }

  private get enabled(): boolean {
    return !!this.host.app.prefs.get('autosave');
  }

  /** Start the timer, focus and heartbeat listeners. */
  start(): void {
    window.clearInterval(this.timer);
    this.timer = window.setInterval(() => {
      this.backend.heartbeat?.(this.session);
      void this.maybeWrite('tick');
    }, 20_000);
    if (!this.listenersBound) {
      this.listenersBound = true;
      window.addEventListener('blur', () => void this.maybeWrite('blur'));
      document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'hidden') void this.maybeWrite('blur');
      });
    }
  }

  maybeWrite(reason: 'tick' | 'blur'): Promise<void> | void {
    const store = this.host.app.store;
    if (store.previewing || store.inTransaction) return;
    const due = autosaveDue({
      enabled: this.enabled,
      dirty: this.host.dirty,
      changedSinceLast: store.revision !== this.lastRevision,
      now: Date.now(),
      lastWrite: this.lastWrite,
      minutes: autosaveMinutes(this.host.app),
      reason,
    });
    if (due) return this.writeNow();
  }

  /** Write the Auto Save file now (unless a write is running). */
  writeNow(): Promise<void> {
    if (this.writing) return this.writing;
    const app = this.host.app;
    // An open drag preview or dialog transaction is not committed yet; skip saving transient edits.
    if (app.store.previewing || app.store.inTransaction) return Promise.resolve();
    const revision = app.store.revision;
    let text: string;
    try {
      text = JSON.stringify(app.store.data);
    } catch (err) {
      this.report(err);
      return Promise.resolve();
    }
    const key = this.key;
    const generation = this.generation;
    this.writing = this.backend
      .write({ key, session: this.session, name: this.host.displayName(), path: this.host.filePath, text })
      .then(() => {
        if (generation !== this.generation || key !== this.key) return;
        this.lastRevision = revision;
        this.lastWrite = Date.now();
      })
      .catch((err) => {
        if (generation === this.generation && key === this.key) this.report(err);
      })
      .finally(() => {
        this.writing = null;
      });
    return this.writing;
  }

  private report(err: unknown): void {
    console.warn('Auto Save failed', err);
    if (this.failed) return;
    this.failed = true;
    const why = err instanceof Error && /quota/i.test(err.name + err.message) ? 'storage is full' : err instanceof Error ? err.message : String(err);
    this.host.app.ui.toast(`Auto Save failed (${why}). Save your work with File › Save.`, 'error');
  }

  /** Remove this document's recovery copy after any outstanding write finishes. */
  async clear(): Promise<void> {
    const key = this.key;
    this.generation++;
    this.lastRevision = -1;
    if (this.writing) await this.writing;
    await this.backend.remove(key).catch(() => undefined);
  }

  /** If edits arrived during the file write, protect those newer edits immediately. */
  async saved(): Promise<void> {
    if (!this.host.dirty) {
      this.lastWrite = Date.now();
      return this.clear();
    }
    const generation = this.generation;
    if (this.writing) await this.writing;
    if (generation !== this.generation) return;
    this.lastRevision = -1;
    if (this.enabled && this.host.dirty) await this.writeNow();
  }

  /** Another document replaces this one (its changes were saved or discarded). */
  newDocument(): void {
    void this.clear();
    this.key = newDocKey();
    this.failed = false;
    this.lastRevision = this.host.dirty ? -1 : this.host.app.store.revision;
    this.lastWrite = Date.now();
  }

  /** A recovered entry becomes this document's Auto Save. */
  adopt(entry: AutosaveEntry): void {
    this.key = entry.key;
    this.failed = false;
    this.lastRevision = this.host.app.store.revision;
    this.lastWrite = Date.now();
    void this.backend.claim(entry.key, this.session).catch(() => undefined);
  }

  /** Auto Save entries that can be recovered from this session. */
  async recoverable(): Promise<AutosaveEntry[]> {
    try {
      return recoverable(await this.backend.list(), this.session);
    } catch {
      return [];
    }
  }
}

// ---------------------------------------------------------------------------
// The recovery window (start-up, File > Manage Auto Archives in the browser)

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function sizeText(n: number): string {
  if (n >= 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

function timeText(t: number): string {
  const d = new Date(t);
  const today = new Date();
  const same = d.toDateString() === today.toDateString();
  return same ? `Today ${d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}` : d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

export interface RecoveryOptions {
  /** Start-up: explains that the program closed without saving. */
  startup: boolean;
  open(entry: AutosaveEntry): Promise<boolean>;
}

/**
 * List Auto Save files left behind: Open recovers one (it opens with unsaved
 * changes, so Save keeps it), Delete discards one. Resolves when closed.
 */
export function openRecoveryDialog(manager: AutosaveManager, entries: AutosaveEntry[], opts: RecoveryOptions): Promise<void> {
  return new Promise((resolve) => {
    let list = [...entries];
    const frame = openFrame({
      title: opts.startup ? 'Recover Unsaved Plans' : 'Auto Save Files',
      className: 'recover-dialog',
      width: 600,
      onCancel: () => close(),
    });
    const close = (): void => {
      frame.close();
      resolve();
    };
    const intro = h(
      'p',
      'recover-intro',
      opts.startup
        ? 'Open Architect closed before these plans were saved. Open one to recover its Auto Save file, then save it.'
        : 'Auto Save files of plans with unsaved changes. Open one to recover it, then save it.',
    );
    const wrap = h('div', 'recover-wrap');
    const render = (): void => {
      wrap.replaceChildren();
      if (!list.length) {
        wrap.append(h('p', 'cdlg-note', 'There are no Auto Save files.'));
        return;
      }
      const table = h('table', 'recover-table');
      const head = h('tr');
      for (const t of ['Plan', 'Auto saved', 'Size', '']) head.append(h('th', '', t));
      const thead = h('thead');
      thead.append(head);
      const body = h('tbody');
      for (const e of list) {
        const tr = h('tr');
        const name = h('td', 'recover-name');
        name.append(h('strong', '', e.name || 'Untitled'), h('span', 'recover-path', e.path ?? 'Never saved to a file'));
        name.title = e.path ?? '';
        const actions = h('td', 'recover-actions');
        const openBtn = dialogButton(
          'Open',
          () => {
            if (openBtn.disabled) return;
            openBtn.disabled = true;
            void opts
              .open(e)
              .then((ok) => {
                if (ok) close();
                else openBtn.disabled = false;
              })
              .catch(() => {
                openBtn.disabled = false;
              });
          },
          { primary: list.length === 1, title: `Recover ${e.name || 'Untitled'}` },
        );
        actions.append(
          openBtn,
          dialogButton(
            'Delete',
            () => {
              void manager.backend.remove(e.key).then(() => {
                list = list.filter((x) => x.key !== e.key);
                render();
              });
            },
            { title: 'Delete this Auto Save file' },
          ),
        );
        tr.append(name, h('td', 'recover-time', timeText(e.time)), h('td', 'recover-size', sizeText(e.size)), actions);
        body.append(tr);
      }
      table.append(thead, body);
      wrap.append(table);
    };
    render();
    frame.body.append(intro, wrap);
    frame.footerRight.append(dialogButton('Close', () => close()));
    (frame.footerRight.querySelector('button') as HTMLButtonElement | null)?.focus();
  });
}

// ---------------------------------------------------------------------------
// Preferences > File Management and > General (Startup) [M p.132-135].
// Replaces the core 'core.autosave' section (registered earlier by core/commands.ts).

registerPrefsSection({
  id: 'core.autosave',
  title: 'File Management',
  order: 2,
  path: ['File Management'],
  keywords: ['auto save', 'autosave', 'archive', 'backup', 'recover'],
  fields: (app) => {
    const on = !!app.prefs.get('autosave');
    const desktop = app.files.isDesktop;
    return [
      { kind: 'checkbox', label: 'Auto Save', value: on, set: (v) => app.prefs.set('autosave', v) },
      ...(on
        ? [
            {
              kind: 'number' as const,
              label: 'Auto Save every',
              value: autosaveMinutes(app),
              min: 1,
              max: 120,
              step: 1,
              unit: 'minutes',
              set: (v: number) => app.prefs.set('autosaveMinutes', Math.max(1, Math.min(120, Math.round(v)))),
            },
          ]
        : []),
      {
        kind: 'select',
        label: 'Auto Archive Files',
        value: archiveMode(app),
        options: [
          { value: 'hourly', label: 'Hourly' },
          { value: 'daily', label: 'Daily' },
          { value: 'previous', label: 'Previous Save' },
          { value: 'off', label: 'Off' },
        ],
        set: (v) => app.prefs.set('autoArchive', v),
      },
      { kind: 'checkbox', label: 'Auto Archive Warning', value: app.prefs.get('autoArchiveWarning') !== false, set: (v) => app.prefs.set('autoArchiveWarning', v) },
      {
        kind: 'number',
        label: 'Maximum dated backups per plan',
        value: archiveMax(app),
        min: 1,
        max: 999,
        step: 1,
        set: (v) => app.prefs.set('autoArchiveMax', Math.max(1, Math.round(v))),
      },
      {
        kind: 'info',
        label: 'Archive folder',
        value: desktop
            ? 'Daily and hourly backups share the limit. Older dated backups are removed first. Previous Save keeps one separate copy.'
          : 'In the browser, saving downloads a copy; Auto Save files stay in this browser (File › Manage Auto Archives).',
      },
    ];
  },
});

registerPrefsSection({
  id: 'core.startup',
  title: 'Startup',
  order: 1,
  path: ['General'],
  keywords: ['startup', 'start up', 'launch', 'new plan', 'last plan'],
  fields: (app) => [
    {
      kind: 'select',
      label: 'When the program starts',
      value: app.prefs.get('startup') === 'last' && app.files.isDesktop ? 'last' : 'new',
      options: [{ value: 'new', label: 'Open New Plan' }, ...(app.files.isDesktop ? [{ value: 'last', label: 'Open Last Plan' }] : [])],
      set: (v) => app.prefs.set('startup', v),
    },
  ],
});
