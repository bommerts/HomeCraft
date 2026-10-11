// Offline license keys.
//
//   key = base64url(JSON payload) + "." + base64url(ECDSA P-256 / SHA-256 signature)
//
// The signature (IEEE P1363 r||s, as WebCrypto produces it) covers the ASCII
// bytes of the first part, exactly as it appears in the key. Keys are checked
// with WebCrypto against the public JWK in public-key.ts; they are issued with
// scripts/license-issue.mjs (see docs/LICENSING.md). Pure: works in browsers,
// Electron and Node (globalThis.crypto.subtle).

export type Edition = 'Personal' | 'Pro' | 'Educational';
export const EDITIONS: readonly Edition[] = ['Personal', 'Pro', 'Educational'];

export interface LicensePayload {
  /** License id (unique per issued key). */
  id: string;
  name: string;
  email: string;
  edition: Edition;
  /** Issue date, ISO (YYYY-MM-DD or full timestamp). */
  issued: string;
  /** Last valid day, ISO; absent = perpetual. */
  expires?: string;
}

export type LicenseFailure = 'format' | 'signature' | 'expired' | 'unsupported';

export type LicenseCheck = { ok: true; payload: LicensePayload } | { ok: false; code: LicenseFailure; reason: string; payload?: LicensePayload };

// ---------------------------------------------------------------------------
// base64url

export function base64urlEncode(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function base64urlDecode(text: string): Uint8Array {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) throw new Error('Not base64url');
  const b64 = text.replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

const utf8 = (s: string): Uint8Array => new TextEncoder().encode(s);

// ---------------------------------------------------------------------------
// Keys

/** Remove whitespace and line breaks a pasted key may have picked up. */
export function normalizeKey(raw: string): string {
  return raw.replace(/\s+/g, '').trim();
}

function validPayload(x: unknown): x is LicensePayload {
  if (!x || typeof x !== 'object') return false;
  const p = x as Record<string, unknown>;
  const s = (k: string): boolean => typeof p[k] === 'string' && (p[k] as string).trim() !== '';
  return (
    s('id') &&
    s('name') &&
    s('email') &&
    s('issued') &&
    EDITIONS.includes(p.edition as Edition) &&
    (p.expires === undefined || p.expires === null || typeof p.expires === 'string')
  );
}

/** Read a key's payload WITHOUT checking its signature (for previews). Null if it is not a key. */
export function decodeLicenseKey(raw: string): LicensePayload | null {
  const key = normalizeKey(raw);
  const parts = key.split('.');
  if (parts.length !== 2 || !parts[0] || !parts[1]) return null;
  try {
    const payload = JSON.parse(new TextDecoder().decode(base64urlDecode(parts[0])));
    return validPayload(payload) ? payload : null;
  } catch {
    return null;
  }
}

/** The moment a license stops being valid (end of its `expires` day, UTC), or null if perpetual. */
export function expiryTime(p: Pick<LicensePayload, 'expires'>): number | null {
  if (!p.expires) return null;
  const t = Date.parse(/^\d{4}-\d{2}-\d{2}$/.test(p.expires) ? `${p.expires}T23:59:59.999Z` : p.expires);
  return Number.isFinite(t) ? t : null;
}

export function isExpired(p: Pick<LicensePayload, 'expires'>, now: Date = new Date()): boolean {
  const t = expiryTime(p);
  return t !== null && now.getTime() > t;
}

function publicOnly(jwk: JsonWebKey): JsonWebKey {
  return { kty: jwk.kty, crv: jwk.crv, x: jwk.x, y: jwk.y };
}

function subtle(): SubtleCrypto {
  const s = (globalThis as { crypto?: Crypto }).crypto?.subtle;
  if (!s) throw new Error('This environment has no WebCrypto (crypto.subtle).');
  return s;
}

/** Verify a key's signature and expiry. Never throws. */
export async function verifyLicenseKey(raw: string, publicJwk: JsonWebKey, now: Date = new Date()): Promise<LicenseCheck> {
  const key = normalizeKey(raw);
  const parts = key.split('.');
  const payload = decodeLicenseKey(key);
  if (parts.length !== 2 || !payload) return { ok: false, code: 'format', reason: "That doesn't look like a license key. Paste the whole key from your purchase email." };
  let sig: Uint8Array;
  try {
    sig = base64urlDecode(parts[1]);
  } catch {
    return { ok: false, code: 'format', reason: 'The license key is damaged (its signature part is not readable).', payload };
  }
  let ok = false;
  try {
    const s = subtle();
    const pub = await s.importKey('jwk', publicOnly(publicJwk), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
    ok = await s.verify({ name: 'ECDSA', hash: 'SHA-256' }, pub, sig as BufferSource, utf8(parts[0]) as BufferSource);
  } catch (err) {
    return { ok: false, code: 'unsupported', reason: `The license could not be checked: ${err instanceof Error ? err.message : String(err)}`, payload };
  }
  if (!ok) return { ok: false, code: 'signature', reason: 'This license key is not valid. Check that it was copied completely and exactly.', payload };
  if (isExpired(payload, now)) return { ok: false, code: 'expired', reason: `This license expired on ${payload.expires}.`, payload };
  return { ok: true, payload };
}

/** Sign a payload with a private JWK (used by tests; scripts/license-issue.mjs does the same in Node). */
export async function signLicense(payload: LicensePayload, privateJwk: JsonWebKey): Promise<string> {
  const s = subtle();
  const priv = await s.importKey('jwk', { kty: privateJwk.kty, crv: privateJwk.crv, x: privateJwk.x, y: privateJwk.y, d: privateJwk.d }, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign']);
  const body: LicensePayload = { id: payload.id, name: payload.name, email: payload.email, edition: payload.edition, issued: payload.issued };
  if (payload.expires) body.expires = payload.expires;
  const head = base64urlEncode(utf8(JSON.stringify(body)));
  const sig = new Uint8Array(await s.sign({ name: 'ECDSA', hash: 'SHA-256' }, priv, utf8(head) as BufferSource));
  return `${head}.${base64urlEncode(sig)}`;
}

/** Same person? Names and emails compare case-insensitively with collapsed spaces. */
export function sameText(a: string, b: string): boolean {
  const n = (s: string): string => s.trim().replace(/\s+/g, ' ').toLowerCase();
  return n(a) === n(b);
}

/** "jane@example.com" -> "j•••@example.com" (for messages that should not echo a whole address). */
export function maskEmail(email: string): string {
  const [user, domain] = email.split('@');
  if (!domain) return email;
  return `${user.slice(0, 1)}•••@${domain}`;
}
