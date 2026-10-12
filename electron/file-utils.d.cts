// Types for file-utils.cjs (imported by the unit tests).

type Fsp = typeof import('node:fs/promises');

export declare const ARCHIVE_MODES: readonly ['previous', 'daily', 'hourly', 'off'];
export declare function archiveFileName(planPath: string, mode: string, date?: Date): string;
export declare function archiveDirName(planPath: string): string;
export declare function safeKey(key: string): string;
export declare function planArgFromArgv(argv: string[], cwd?: string): string | null;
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
