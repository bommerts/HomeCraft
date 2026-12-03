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

/** A file-name-safe form of an autosave document key. */
function safeKey(key) {
  return String(key).replace(/[^\w-]+/g, '_').slice(0, 80) || 'untitled';
}

/** The first .house file named on a command line (Explorer's "Open", "Open With", a second instance). */
function planArgFromArgv(argv, cwd) {
  if (!Array.isArray(argv)) return null;
  for (const a of argv.slice(1)) {
    if (typeof a !== 'string' || !a || a.startsWith('-')) continue;
    if (path.extname(a).toLowerCase() !== '.house') continue;
    return path.resolve(cwd || process.cwd(), a);
  }
  return null;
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

module.exports = { ARCHIVE_MODES, archiveFileName, archiveDirName, safeKey, planArgFromArgv, writeFileAtomic, restoreBounds };
