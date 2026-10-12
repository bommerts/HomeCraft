// Product facts shown in Help > About and written into exported files: the
// product name and version from package.json.

import pkgText from '../../package.json?raw';

interface PackageInfo {
  version?: string;
  productName?: string;
}

const pkg: PackageInfo = (() => {
  try {
    return JSON.parse(pkgText) as PackageInfo;
  } catch {
    return {};
  }
})();

export const PRODUCT_NAME = pkg.productName || 'Open 3D House Designer';
export const APP_VERSION = pkg.version || '0.0.0';

/** "Version 0.1.0 (development build, desktop, Electron 33.2)". */
export function versionLine(userAgent = typeof navigator === 'undefined' ? '' : navigator.userAgent, dev = !!import.meta.env?.DEV): string {
  const electron = /Electron\/([\d.]+)/.exec(userAgent)?.[1];
  const chrome = /Chrome\/([\d.]+)/.exec(userAgent)?.[1];
  const where = electron ? `desktop, Electron ${electron.split('.').slice(0, 2).join('.')}` : chrome ? `browser, Chromium ${chrome.split('.')[0]}` : 'browser';
  return `Version ${APP_VERSION} (${dev ? 'development build' : 'build'}, ${where})`;
}
