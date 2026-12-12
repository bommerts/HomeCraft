// File access: the Electron desktop bridge (electron/preload.cjs exposes
// window.desktop) with browser fallbacks (download links and file inputs).

import type { FileFilter, Files, OpenedFile } from './app';
import type { PlanSavePoint, PlanStore } from './model';

export interface OpenedPlan {
  path: string | null;
  name?: string;
  text?: string;
  data?: ArrayBuffer | Uint8Array;
}

/** What electron/preload.cjs exposes as `window.desktop`. */
export interface DesktopApi {
  /** Save a plan as UTF-8 text; asks for a path when `saveAs` or no suggested path. */
  savePlan(text: string, suggestedPath: string | null, saveAs: boolean, archive?: string, archiveMax?: number): Promise<string | null>;
  openPlan(): Promise<OpenedPlan | null>;
  /** Reopen a recent native plan or consume a one-time OS import request. */
  openPlanPath?(path: string): Promise<OpenedPlan | null>;
  setTitle(title: string): Promise<void>;
  /** Save any file through a native dialog. Returns the saved path or null. */
  saveFile(opts: { suggestedName: string; filters?: FileFilter[]; data: string | Uint8Array }): Promise<string | null>;
  /** Open any file through a native dialog. */
  openFile(opts: { filters?: FileFilter[]; binary?: boolean }): Promise<{ path: string; name: string; text?: string; data?: Uint8Array } | null>;
}

export function desktopApi(): DesktopApi | undefined {
  return (window as unknown as { desktop?: DesktopApi }).desktop;
}

async function toBytes(data: string | Blob | ArrayBuffer): Promise<string | Uint8Array> {
  if (typeof data === 'string') return data;
  if (data instanceof ArrayBuffer) return new Uint8Array(data);
  return new Uint8Array(await data.arrayBuffer());
}

function mimeFor(name: string): string {
  const ext = name.split('.').pop()?.toLowerCase() ?? '';
  const map: Record<string, string> = {
    json: 'application/json',
    house: 'application/json',
    svg: 'image/svg+xml',
    png: 'image/png',
    jpg: 'image/jpeg',
    jpeg: 'image/jpeg',
    pdf: 'application/pdf',
    csv: 'text/csv',
    txt: 'text/plain',
    dxf: 'application/dxf',
    obj: 'text/plain',
    gltf: 'model/gltf+json',
    glb: 'model/gltf-binary',
    html: 'text/html',
  };
  return map[ext] ?? 'application/octet-stream';
}

export class AppFiles implements Files {
  readonly desktop = desktopApi();
  get isDesktop(): boolean {
    return !!this.desktop;
  }

  async save(suggestedName: string, data: string | Blob | ArrayBuffer, filters?: FileFilter[]): Promise<string | null> {
    if (this.desktop) {
      return this.desktop.saveFile({ suggestedName, filters, data: await toBytes(data) });
    }
    const blob = data instanceof Blob ? data : new Blob([data], { type: mimeFor(suggestedName) });
    downloadBlob(blob, suggestedName);
    return suggestedName;
  }

  async open(filters: FileFilter[], binary = false): Promise<OpenedFile | null> {
    if (this.desktop) {
      const r = await this.desktop.openFile({ filters, binary });
      if (!r) return null;
      const out: OpenedFile = { name: r.name, path: r.path };
      if (r.text !== undefined) out.text = r.text;
      if (r.data) out.data = r.data.buffer.slice(r.data.byteOffset, r.data.byteOffset + r.data.byteLength) as ArrayBuffer;
      return out;
    }
    const file = await pickFile(filters);
    if (!file) return null;
    const out: OpenedFile = { name: file.name, path: null };
    if (binary) out.data = await file.arrayBuffer();
    else out.text = await file.text();
    return out;
  }
}

export function downloadBlob(blob: Blob, name: string): void {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

/** Browser file picker; resolves null if the user cancels. */
export function pickFile(filters: FileFilter[]): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    const accept = filters.flatMap((f) => f.extensions.filter((e) => e !== '*').map((e) => `.${e}`));
    if (accept.length) input.accept = accept.join(',');
    let done = false;
    input.onchange = () => {
      done = true;
      resolve(input.files?.[0] ?? null);
    };
    // 'cancel' fires in modern browsers when the dialog is dismissed.
    input.addEventListener('cancel', () => {
      if (!done) resolve(null);
    });
    input.click();
  });
}

/** Serialize writes and keep the saved state attached to the document that requested them. */
export class PlanSaves {
  private document = 0;
  private saved: PlanSavePoint | null = null;
  private pending: Promise<boolean> | null = null;

  constructor(private readonly store: PlanStore) {}

  reset(unsaved = false): void {
    this.document++;
    this.saved = unsaved ? null : this.store.savePoint();
  }

  get dirty(): boolean {
    return !this.saved || !this.store.matchesSavePoint(this.saved);
  }

  get busy(): boolean {
    return !!this.pending;
  }

  /** Consent to discard applies only to the revision seen by the user. */
  async approveReplacement(ask: () => Promise<boolean>): Promise<number | null> {
    const revision = this.store.revision;
    if (this.pending) await this.pending.catch(() => false);
    if (!this.canReplace(revision)) return null;
    if (this.dirty && !(await ask())) return null;
    return this.canReplace(revision) ? revision : null;
  }

  canReplace(revision: number): boolean {
    return !this.pending && !this.store.previewing && !this.store.inTransaction && this.store.revision === revision;
  }

  /** A completed write only permits closing or replacing a plan if no new changes remain. */
  save(write: (text: string) => Promise<string | null>, onSaved: (path: string) => void | Promise<void>): Promise<boolean> {
    const doc = this.document;
    const run = async (): Promise<boolean> => {
      if (doc !== this.document || this.store.previewing || this.store.inTransaction) return false;
      const point = this.store.savePoint();
      const path = await write(JSON.stringify(this.store.data));
      if (!path || doc !== this.document) return false;
      this.saved = point;
      await onSaved(path);
      return doc === this.document && !this.dirty && !this.store.previewing && !this.store.inTransaction;
    };
    // Capture the data and destination only at the front of the queue. A preceding
    // Save As may have changed the path, and pending requests need no plan copies.
    const task = this.pending ? this.pending.then(run, run) : run();
    this.pending = task;
    return task.finally(() => {
      if (this.pending === task) this.pending = null;
    });
  }
}
