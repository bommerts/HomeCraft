// Installs the npm packages only when they are missing or out of date, so
// pressing F5 in VS Code works on a fresh clone and stays fast afterwards.
// Run by the "Install packages if needed" task in .vscode/tasks.json.

import { existsSync, readFileSync, statSync, utimesSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

const root = join(import.meta.dirname, '..');
const marker = join(root, 'node_modules', '.package-lock.json');
const lockfile = join(root, 'package-lock.json');

function electronInstalled() {
  const pathTxt = join(root, 'node_modules', 'electron', 'path.txt');
  if (!existsSync(pathTxt)) return false;
  const exe = readFileSync(pathTxt, 'utf8').trim();
  return existsSync(join(root, 'node_modules', 'electron', 'dist', exe));
}

/** Run a fixed command line through the shell (npm is a .cmd script on Windows). */
function run(commandLine) {
  const r = spawnSync(commandLine, { cwd: root, stdio: 'inherit', shell: true });
  if (r.status !== 0) process.exit(r.status ?? 1);
}

const stale = !existsSync(marker) || statSync(lockfile).mtimeMs > statSync(marker).mtimeMs;
if (stale) {
  console.log('Installing packages (npm install)...');
  run('npm install');
  // npm leaves the marker untouched when nothing changed; touch it so the
  // next run doesn't install again.
  if (existsSync(marker)) {
    const now = new Date();
    utimesSync(marker, now, now);
  }
}
if (!electronInstalled()) {
  console.log('Downloading Electron...');
  run('node node_modules/electron/install.js');
}
console.log('Packages are up to date.');
