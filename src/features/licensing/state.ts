// The current license (verified at start-up and on activation). The app is
// fully functional without one; other features may read isLicensed() /
// licenseInfo() (e.g. to show a badge), never to disable anything.

import type { LicensePayload } from './license';

export interface LicenseInfo extends LicensePayload {
  /** 'valid', or 'expired' (the key verified but its end date has passed). */
  status: 'valid' | 'expired';
  /** When it was activated on this computer (ISO). */
  activated?: string;
}

/** What is saved in preferences under 'license'. */
export interface StoredLicense {
  key: string;
  activated: string;
}

let current: LicenseInfo | null = null;
const listeners: (() => void)[] = [];

/** True when a valid, unexpired license is activated. */
export function isLicensed(): boolean {
  return current?.status === 'valid';
}

/** The activated license (valid or expired), or null for the community edition. */
export function licenseInfo(): LicenseInfo | null {
  return current ? { ...current } : null;
}

export function setLicense(info: LicenseInfo | null): void {
  current = info;
  for (const fn of listeners) {
    try {
      fn();
    } catch (err) {
      console.error(err);
    }
  }
}

/** Called whenever the license changes (activation, deactivation, start-up check). */
export function onLicenseChange(fn: () => void): void {
  listeners.push(fn);
}
