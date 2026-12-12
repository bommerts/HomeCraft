// Pure helpers for the desktop shell (no Electron imports, so the unit tests
// can load them): atomic writes, Chief-style archive names, the plan path on
// the command line and restoring a saved window placement.

const path = require('node:path');
const crypto = require('node:crypto');

/** Auto Archive Files modes (Preferences > File Management) [M p.74, 135]. */
const ARCHIVE_MODES = ['previous', 'daily', 'hourly', 'off'];

/**
 * The archive copy's file name for a plan, Chief's naming [M p.74]:
 * Previous Save "Jones.house", Daily "Jones_2026_1_15.house", Hourly
 * "Jones_2026_1_15_13.house".
 */
function archiveFileName(planPath, mode, date = new Date()) {
  const ext = path.extname(planPath) || '.house';
  const base = path.basename(planPath, ext);
  const d = `${date.getFullYear()}_${date.getMonth() + 1}_${date.getDate()}`;
  if (mode === 'daily') return `${base}_${d}${ext}`;
  if (mode === 'hourly') return `${base}_${d}_${date.getHours()}${ext}`;
  return `${base}${ext}`;
}

/** One Archive folder per plan file: "<name>_<8 hex of the full path>" (two "House.house" files never share one). */
function archiveDirName(planPath) {
  const resolved = path.resolve(planPath);
  const key = process.platform === 'win32' ? resolved.toLowerCase() : resolved;
  const hash = crypto.createHash('sha1').update(key).digest('hex').slice(0, 8);
  const base = path.basename(resolved, path.extname(resolved)).replace(/[^\w .()-]+/g, '_').slice(0, 60) || 'Plan';
  return `${base}_${hash}`;
}

/** Only the exact daily/hourly names we generate. Never prune Previous Save or a user's other files. */
async function datedArchives(fsp, dir, planPath) {
  const ext = path.extname(planPath) || '.house';
  const prefix = path.basename(planPath, ext) + '_';
  const found = [];
  for (const e of await fsp.readdir(dir, { withFileTypes: true })) {
    if (!e.isFile() || !e.name.startsWith(prefix) || !e.name.endsWith(ext)) continue;
    const stamp = e.name.slice(prefix.length, -ext.length);
    if (!/^\d{4}_\d{1,2}_\d{1,2}(?:_\d{1,2})?$/.test(stamp)) continue;
    const [year, month, day, hour] = stamp.split('_').map(Number);
    const date = new Date(year, month - 1, day, hour ?? 0);
    if (archiveFileName(planPath, hour === undefined ? 'daily' : 'hourly', date) === e.name) found.push(e.name);
  }
  return found;
}

/** Stage the old version first, but never replace or prune a backup if the plan save fails. */
async function savePlanFile(fsp, filePath, text, dir, mode, maxFiles, date = new Date()) {
  // Native Save As can accept a name typed outside its filter. Windows ignores trailing dots and spaces.
  if (/\.plan[ .]*$/i.test(filePath)) throw new Error('Chief Architect .plan files are import-only. Choose a .house filename to save your changes.');
  if (!ARCHIVE_MODES.includes(mode) || mode === 'off') return writeFileAtomic(fsp, filePath, text);
  // Saves are serialized. Reuse one staging name in the plan's private folder after an interrupted save.
  const tmp = path.join(dir, '.open-architect-archive.tmp');
  try {
    await fsp.access(filePath);
    await fsp.mkdir(dir, { recursive: true });
    await fsp.rm(tmp, { force: true });
    await fsp.copyFile(filePath, tmp, fsp.constants.COPYFILE_EXCL);
  } catch (err) {
    // A new plan has no previous version. A backup error must not prevent saving the plan.
    if (err.code !== 'ENOENT') console.warn('Auto Archive failed', err);
    return writeFileAtomic(fsp, filePath, text);
  }
  try {
    await writeFileAtomic(fsp, filePath, text);
  } catch (err) {
    await fsp.rm(tmp, { force: true }).catch(() => {});
    throw err;
  }
  try {
    const current = archiveFileName(filePath, mode, date);
    await fsp.rename(tmp, path.join(dir, current));
    if (mode === 'previous') return;
    const limit = Number.isFinite(maxFiles) && maxFiles >= 1 ? Math.min(999, Math.round(maxFiles)) : 30;
    const older = (await datedArchives(fsp, dir, filePath)).filter((f) => f !== current);
    if (older.length < limit) return;
    // Use modification time so daily and hourly versions from the same day stay in order.
    const versions = [];
    for (const name of older) {
      const file = path.join(dir, name);
      versions.push({ file, time: (await fsp.stat(file)).mtimeMs });
    }
    versions.sort((a, b) => b.time - a.time);
    for (const v of versions.slice(limit - 1)) {
      // A locked file must not prevent cleanup of every other expired version.
      await fsp.rm(v.file, { force: true }).catch((err) => console.warn('Archive cleanup failed', err));
    }
  } catch (err) {
    console.warn('Auto Archive failed', err);
  }
}

/** A file-name-safe form of an autosave document key. */
function safeKey(key) {
  return String(key).replace(/[^\w-]+/g, '_').slice(0, 80) || 'untitled';
}

/** Reconcile the index with completed writes, including a crash between the two atomic renames. */
async function readAutosaves(fsp, dir) {
  const index = new Map();
  let files;
  try {
    files = await fsp.readdir(dir, { withFileTypes: true });
  } catch (err) {
    if (err.code === 'ENOENT') return index;
    throw err;
  }
  const metadata = new Map();
  try {
    const list = JSON.parse(await fsp.readFile(path.join(dir, 'index.json'), 'utf8'));
    if (Array.isArray(list)) for (const e of list) if (e && typeof e.key === 'string') metadata.set(e.key, e);
  } catch {
    // A missing or unreadable index must not hide the actual recovery files.
  }
  for (const entry of files) {
    if (!entry.isFile()) continue;
    const file = entry.name;
    const full = path.join(dir, file);
    if (/^\.(?:index\.json|[\w-]{1,80}_auto_save\.house)\.\d+\.[a-z0-9]+\.[a-z0-9]+\.tmp$/.test(file)) {
      await fsp.rm(full, { force: true }).catch(() => {});
      continue;
    }
    const key = /^([\w-]{1,80})_auto_save\.house$/.exec(file)?.[1];
    if (!key) continue;
    const e = metadata.get(key);
    const saved = e?.file === file ? e : undefined;
    // A single inaccessible file must not hide other recoverable plans.
    const stat = await fsp.stat(full).catch(() => null);
    if (!stat) continue;
    index.set(key, {
      key,
      file,
      size: stat.size,
      time: stat.mtimeMs,
      session: typeof saved?.session === 'string' ? saved.session : '',
      name: typeof saved?.name === 'string' ? saved.name : `Recovered plan (${key})`,
      path: typeof saved?.path === 'string' ? saved.path : null,
    });
  }
  return index;
}

/** Called from the serialized autosave queue. A failed index write must reach the renderer. */
async function saveAutosaveIndex(fsp, dir, index) {
  await writeFileAtomic(fsp, path.join(dir, 'index.json'), JSON.stringify([...index.values()]));
}

/** The first supported plan named on a command line or passed by a second instance. */
function planArgFromArgv(argv, cwd) {
  if (!Array.isArray(argv)) return null;
  for (const a of argv.slice(1)) {
    if (typeof a !== 'string' || !a || a.startsWith('-')) continue;
    if (!['.house', '.plan'].includes(path.extname(a).toLowerCase())) continue;
    return path.resolve(cwd || process.cwd(), a);
  }
  return null;
}

/** Chief drawings are binary import sources. Only native plans contain JSON. */
async function readPlanFile(fsp, filePath) {
  if (path.extname(filePath).toLowerCase() === '.plan') return { path: filePath, data: await fsp.readFile(filePath) };
  return { path: filePath, text: await fsp.readFile(filePath, 'utf8') };
}

/**
 * Write a file without ever leaving a truncated original: write a temporary
 * file in the same folder, flush it to disk, then rename it over the target
 * (an atomic replace on the same volume). Renames are retried briefly, since
 * antivirus scanners and indexers hold new files open for a moment on Windows.
 */
let tmpSeq = 0;

async function writeFileAtomic(fsp, filePath, data, { retries = 6, delay = 60 } = {}) {
  const dir = path.dirname(filePath);
  tmpSeq = (tmpSeq + 1) % 0x1000000;
  const tmp = path.join(dir, `.${path.basename(filePath)}.${process.pid}.${Date.now().toString(36)}.${tmpSeq.toString(36)}.tmp`);
  const fh = await fsp.open(tmp, 'w');
  let wrote = false;
  try {
    if (typeof data === 'string') await fh.writeFile(data, 'utf8');
    else await fh.writeFile(data);
    await fh.sync();
    wrote = true;
  } finally {
    await fh.close();
    if (!wrote) await fsp.rm(tmp, { force: true }).catch(() => {});
  }
  for (let i = 0; ; i++) {
    try {
      await fsp.rename(tmp, filePath);
      return;
    } catch (err) {
      const busy = err && (err.code === 'EPERM' || err.code === 'EBUSY' || err.code === 'EACCES');
      if (!busy || i >= retries) {
        await fsp.rm(tmp, { force: true }).catch(() => {});
        throw err;
      }
      await new Promise((r) => setTimeout(r, delay * (i + 1)));
    }
  }
}

/**
 * A saved window placement that still fits on one of the displays, else null.
 * `displays` are work areas {x, y, width, height}.
 */
function restoreBounds(saved, displays, min = { width: 900, height: 600 }) {
  if (!saved || typeof saved !== 'object') return null;
  const { x, y, width, height } = saved;
  if (![x, y, width, height].every((n) => Number.isFinite(n))) return null;
  if (width < min.width || height < min.height) return null;
  // At least 120 x 60 px of the title bar must be on a display.
  const visible = (displays || []).some((d) => {
    const ix = Math.min(x + width, d.x + d.width) - Math.max(x, d.x);
    const iy = Math.min(y + 60, d.y + d.height) - Math.max(y, d.y);
    return ix >= 120 && iy >= 30;
  });
  if (!visible) return null;
  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height), maximized: !!saved.maximized };
}

module.exports = { ARCHIVE_MODES, archiveFileName, archiveDirName, datedArchives, savePlanFile, safeKey, readAutosaves, saveAutosaveIndex, planArgFromArgv, readPlanFile, writeFileAtomic, restoreBounds };
