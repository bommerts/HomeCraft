// Licensing and activation (Chief Architect's Account menu [M p.32]):
// Account › Activate Full Version… (name, email, key), Account › Purchase…
// (editions and where to buy), Help › About showing the version and
// "Licensed to …" or "Community edition — unlicensed", and deactivation.
// Keys are verified offline (license.ts); nothing in the app is ever
// disabled without one. Other features can read isLicensed() /
// licenseInfo() / onLicenseChange().

import './licensing.css';
import type { App } from '../../core/app';
import { registerCommand, registerFeature } from '../../core/registry';
import { decodeLicenseKey, isExpired, expiryTime, maskEmail, normalizeKey, sameText, verifyLicenseKey, type LicensePayload } from './license';
import { EDITIONS, PRODUCT_NAME, PURCHASE_URL, versionLine } from './product';
import { LICENSE_PUBLIC_KEY } from './public-key';
import { isLicensed, licenseInfo, setLicense, type LicenseInfo, type StoredLicense } from './state';

export { isLicensed, licenseInfo, onLicenseChange, type LicenseInfo } from './state';

const PREF_KEY = 'license';

function stored(app: App): StoredLicense | null {
  const v = app.prefs.get(PREF_KEY) as StoredLicense | null | undefined;
  return v && typeof v.key === 'string' && v.key ? v : null;
}

/** Check the saved key at start-up (signature and expiry). */
async function restore(app: App): Promise<void> {
  const s = stored(app);
  if (!s) {
    setLicense(null);
    return;
  }
  const check = await verifyLicenseKey(s.key, LICENSE_PUBLIC_KEY);
  if (check.ok) setLicense({ ...check.payload, status: 'valid', activated: s.activated });
  else if (check.code === 'expired' && check.payload) setLicense({ ...check.payload, status: 'expired', activated: s.activated });
  else {
    console.warn('The saved license key is not valid:', check.reason);
    setLicense(null);
  }
}

const fmtDate = (iso: string | undefined): string => {
  if (!iso) return '';
  const t = /^\d{4}-\d{2}-\d{2}$/.test(iso) ? Date.parse(`${iso}T12:00:00Z`) : Date.parse(iso);
  return Number.isFinite(t) ? new Date(t).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC' }) : iso;
};

/** "Pro edition · expires 31 Dec 2030" / "Personal edition · perpetual". */
export function licenseSummary(p: Pick<LicensePayload, 'edition' | 'expires'>): string {
  const t = expiryTime(p);
  if (t === null) return `${p.edition} edition, perpetual`;
  return `${p.edition} edition, ${isExpired(p) ? 'expired' : 'expires'} ${fmtDate(p.expires)}`;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const HOUSE_ICON =
  '<svg viewBox="0 0 48 48" width="44" height="44" aria-hidden="true"><rect x="1" y="1" width="46" height="46" rx="10" fill="#2f7de1"/><path d="M10 25 24 13l14 12" fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/><path d="M14 22v13h20V22" fill="none" stroke="#fff" stroke-width="3" stroke-linejoin="round"/><rect x="21" y="26" width="6" height="9" fill="#fff"/></svg>';

function licenseCard(info: LicenseInfo | null): HTMLElement {
  const card = el('div', `license-card ${info ? (info.status === 'valid' ? 'licensed' : 'expired') : 'community'}`);
  if (!info) {
    card.append(el('div', 'lc-title', 'Community edition — unlicensed'), el('div', 'lc-sub', 'Every feature is available. A license supports continued development.'));
    return card;
  }
  card.append(el('div', 'lc-title', info.status === 'valid' ? `Licensed to ${info.name}` : `License expired — ${info.name}`));
  card.append(el('div', 'lc-sub', `${licenseSummary(info)} · ${info.email}`));
  const meta = [`License ${info.id}`, `issued ${fmtDate(info.issued)}`];
  if (info.activated) meta.push(`activated ${fmtDate(info.activated)}`);
  card.append(el('div', 'lc-meta', meta.join(' · ')));
  if (info.status === 'expired') card.append(el('div', 'lc-sub', 'Running as the community edition. Renew to keep supporting development.'));
  return card;
}

async function deactivate(app: App): Promise<void> {
  const info = licenseInfo();
  if (!info) return;
  const ok = await app.ui.confirm(`Deactivate the license for ${info.name} on this computer? You can activate it again later with the same key.`, 'Deactivate');
  if (!ok) return;
  app.prefs.set(PREF_KEY, null);
  setLicense(null);
  app.ui.toast('License deactivated. Running as the community edition.');
}

async function showAbout(app: App): Promise<void> {
  const info = licenseInfo();
  const r = await app.ui.dialog({
    title: `About ${PRODUCT_NAME}`,
    width: '480px',
    body: (body) => {
      const head = el('div', 'about-head');
      const icon = el('div', 'about-icon');
      icon.innerHTML = HOUSE_ICON;
      const text = el('div');
      text.append(el('div', 'about-name', PRODUCT_NAME), el('div', 'about-version', versionLine()), el('div', 'muted', 'Draw a house in 2D and walk through it in 3D.'));
      head.append(icon, text);
      body.append(head, licenseCard(info));
      body.append(
        el(
          'p',
          'muted about-small',
          'Built with TypeScript, three.js and Electron (MIT-licensed). Plans are saved as .house files (JSON); lengths are stored in inches.',
        ),
      );
    },
    buttons: [
      ...(info ? [{ id: 'deactivate', label: 'Deactivate', danger: true }] : []),
      ...(isLicensed() ? [] : [{ id: 'purchase', label: 'Purchase…' }]),
      { id: 'activate', label: info ? 'Change License…' : 'Activate Full Version…' },
      { id: 'ok', label: 'Close', primary: true },
    ],
  });
  if (r === 'activate') await activateDialog(app);
  else if (r === 'deactivate') await deactivate(app);
  else if (r === 'purchase') await purchaseDialog(app);
}

/** Account › Purchase…: the editions and the store page (opened in the browser, or copied). */
async function purchaseDialog(app: App): Promise<void> {
  const r = await app.ui.dialog({
    title: 'Purchase',
    width: '480px',
    body: (body) => {
      body.append(
        el('p', '', `${PRODUCT_NAME} is fully functional without a license. A license supports continued development and shows your name in Help › About.`),
      );
      const list = el('ul', 'lic-editions');
      for (const e of EDITIONS) {
        const li = el('li');
        li.append(el('b', '', `${e.name} edition`), document.createTextNode(` — ${e.text}`));
        list.append(li);
      }
      body.append(list);
      const link = el('div', 'lic-link');
      const a = el('a', '', PURCHASE_URL);
      a.href = PURCHASE_URL;
      a.target = '_blank';
      a.rel = 'noopener';
      link.append(el('span', 'fld-label', 'Store'), a);
      body.append(link, el('p', 'muted about-small', 'Your license key arrives by email: enter it with Account › Activate Full Version…'));
    },
    buttons: [
      { id: 'copy', label: 'Copy Link' },
      { id: 'activate', label: 'Activate Full Version…' },
      { id: 'cancel', label: 'Close' },
      { id: 'open', label: 'Open Store Page', primary: true },
    ],
  });
  if (r === 'activate') return activateDialog(app);
  if (r === 'copy') return copyLink(app);
  if (r !== 'open') return;
  // The desktop app opens no windows of its own; fall back to copying the link.
  let opened: Window | null = null;
  try {
    opened = window.open(PURCHASE_URL, '_blank', 'noopener');
  } catch {
    opened = null;
  }
  if (!opened && app.files.isDesktop) await copyLink(app, 'Paste it into your web browser to visit the store.');
}

async function copyLink(app: App, then = ''): Promise<void> {
  try {
    await navigator.clipboard.writeText(PURCHASE_URL);
    app.ui.toast(`Store link copied. ${then}`.trim(), 'success');
  } catch {
    app.ui.toast(`Visit ${PURCHASE_URL} to purchase a license.`);
  }
}

interface ActivationForm {
  name: string;
  email: string;
  key: string;
  error?: string;
}

async function activateDialog(app: App, initial?: ActivationForm): Promise<void> {
  const current = licenseInfo();
  const form: ActivationForm = initial ?? { name: '', email: '', key: '' };
  const r = await app.ui.dialog({
    title: 'Activate Full Version',
    width: '520px',
    body: (body) => {
      const wrap = el('div', 'lic-form');
      if (form.error) wrap.append(el('div', 'lic-error', form.error));
      if (current && !initial) wrap.append(licenseCard(current));
      wrap.append(el('p', 'muted', 'Enter your name, email address and the license key from your purchase email. Activation works offline; nothing is sent anywhere.'));
      const row = (label: string, input: HTMLElement): void => {
        const l = el('label', 'lic-row');
        l.append(el('span', 'fld-label', label), input);
        wrap.append(l);
      };
      const name = el('input', 'fld-input');
      name.value = form.name;
      name.autocomplete = 'name';
      const email = el('input', 'fld-input');
      email.type = 'email';
      email.value = form.email;
      email.autocomplete = 'email';
      const key = el('textarea', 'fld-input lic-key');
      key.rows = 4;
      key.spellcheck = false;
      key.placeholder = 'eyJpZCI6…';
      key.value = form.key;
      row('Name', name);
      row('Email', email);
      row('License key', key);
      const preview = el('div', 'lic-preview');
      wrap.append(preview);
      let checking = 0;
      const show = (cls: '' | 'good' | 'bad', text: string): void => {
        preview.className = `lic-preview ${cls}`.trim();
        preview.textContent = text;
      };
      const update = (): void => {
        form.name = name.value;
        form.email = email.value;
        form.key = key.value;
        const k = normalizeKey(key.value);
        const run = ++checking;
        if (!k) return show('', '');
        const p = decodeLicenseKey(k);
        if (!p) return show('bad', "This doesn't look like a license key yet.");
        show('', `Checking… ${licenseSummary(p)}`);
        // Verify the signature as the key is typed or pasted (offline, a few ms).
        void verifyLicenseKey(k, LICENSE_PUBLIC_KEY).then((check) => {
          if (run !== checking) return;
          if (check.ok) show('good', `✓ Valid license: ${licenseSummary(p)}, issued to ${p.name}`);
          else show('bad', check.reason);
        });
      };
      key.addEventListener('input', () => {
        const p = decodeLicenseKey(key.value);
        // Fill in the owner from the key when the fields are still empty.
        if (p && !name.value.trim()) name.value = p.name;
        if (p && !email.value.trim()) email.value = p.email;
        update();
      });
      name.addEventListener('input', update);
      email.addEventListener('input', update);
      for (const input of [name, email, key]) input.addEventListener('keydown', (e) => e.stopPropagation());
      update();
      body.append(wrap);
      // Focus the first empty field once the dialog has focused its default.
      setTimeout(() => (!name.value ? name : !email.value ? email : key).focus(), 0);
    },
    buttons: [
      ...(current ? [{ id: 'deactivate', label: 'Deactivate', danger: true }] : []),
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Activate', primary: true },
    ],
  });
  if (r === 'deactivate') return deactivate(app);
  if (r !== 'ok') return;
  const error = await activate(app, form);
  if (error) await activateDialog(app, { ...form, error });
}

/** Verify and store a key; returns an error message, or null on success. */
export async function activate(app: App, form: Pick<ActivationForm, 'name' | 'email' | 'key'>): Promise<string | null> {
  const key = normalizeKey(form.key);
  if (!key) return 'Paste your license key.';
  const check = await verifyLicenseKey(key, LICENSE_PUBLIC_KEY);
  if (!check.ok) return check.reason;
  const p = check.payload;
  if (!form.email.trim()) return 'Enter the email address the license was issued to.';
  if (!sameText(form.email, p.email)) return `This key was issued to ${maskEmail(p.email)}. Enter the email address it was issued to.`;
  if (form.name.trim() && !sameText(form.name, p.name)) return `This key was issued to a different name ("${p.name}").`;
  const activated = new Date().toISOString();
  const saved: StoredLicense = { key, activated };
  app.prefs.set(PREF_KEY, saved);
  setLicense({ ...p, status: 'valid', activated });
  app.ui.toast(`License activated — ${p.edition} edition, licensed to ${p.name}. Thank you!`, 'success');
  return null;
}

registerCommand({ id: 'license.activate', label: 'Activate Full Version…', menu: 'Account', order: 3, separator: true, run: (app) => activateDialog(app) });
registerCommand({ id: 'license.purchase', label: 'Purchase…', menu: 'Account', order: 2, run: (app) => purchaseDialog(app) });

registerFeature({
  id: 'licensing',
  init(app) {
    // Replaces the core About box (registered before features load).
    registerCommand({ id: 'help.about', label: 'About Open 3D House Designer', menu: 'Help', order: 2, run: (a) => showAbout(a) });
    void restore(app);
  },
});
