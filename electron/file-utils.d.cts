// Types for file-utils.cjs (imported by the unit tests).

type Fsp = typeof import('node:fs/promises');

export declare const ARCHIVE_MODES: readonly ['previous', 'daily', 'hourly', 'off'];
export declare function archiveFileName(planPath: string, mode: string, date?: Date): string;
export declare function archiveDirName(planPath: string): string;
export declare function datedArchives(fsp: Fsp, dir: string, planPath: string): Promise<string[]>;
export declare function savePlanFile(fsp: Fsp, filePath: string, text: string, dir: string, mode: string, maxFiles?: number, date?: Date): Promise<void>;
export declare function safeKey(key: string): string;
interface AutosaveFile {
  key: string;
  file: string;
  name: string;
  path: string | null;
  time: number;
  size: number;
  session: string;
}
export declare function readAutosaves(fsp: Fsp, dir: string): Promise<Map<string, AutosaveFile>>;
export declare function saveAutosaveIndex(fsp: Fsp, dir: string, index: Map<string, AutosaveFile>): Promise<void>;
export declare function planArgFromArgv(argv: string[], cwd?: string): string | null;
export declare function readPlanFile(fsp: Fsp, filePath: string): Promise<{ path: string; data?: Uint8Array; text?: string }>;
export declare function writeFileAtomic(fsp: Fsp, filePath: string, data: string | Uint8Array, opts?: { retries?: number; delay?: number }): Promise<void>;
export interface Placement {
  x: number;
  y: number;
  width: number;
  height: number;
  maximized: boolean;
}
export declare function restoreBounds(
  saved: unknown,
  displays: { x: number; y: number; width: number; height: number }[],
  min?: { width: number; height: number },
): Placement | null;
