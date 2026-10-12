// Product facts shown in Help › About and Account › Purchase…: the version
// (from package.json) and where licenses are sold.

import pkgText from '../../../package.json?raw';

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

/**
 * Where licenses are bought (Account › Purchase…). Set this to the store
 * page before a release (docs/LICENSING.md).
 */
export const PURCHASE_URL = 'https://github.com/bommerts/Open-3D-House-Designer#licensing';

export const EDITIONS: { name: string; text: string }[] = [
  { name: 'Personal', text: 'For your own home projects.' },
  { name: 'Pro', text: 'For designers and builders working for clients.' },
  { name: 'Educational', text: 'For students and teachers (time-limited).' },
];

/** "Version 0.1.0 (development build, Electron 33.2 desktop)". */
export function versionLine(userAgent = typeof navigator === 'undefined' ? '' : navigator.userAgent, dev = !!import.meta.env?.DEV): string {
  const electron = /Electron\/([\d.]+)/.exec(userAgent)?.[1];
  const chrome = /Chrome\/([\d.]+)/.exec(userAgent)?.[1];
  const where = electron ? `desktop, Electron ${electron.split('.').slice(0, 2).join('.')}` : chrome ? `browser, Chromium ${chrome.split('.')[0]}` : 'browser';
  return `Version ${APP_VERSION} (${dev ? 'development build' : 'build'}, ${where})`;
}
