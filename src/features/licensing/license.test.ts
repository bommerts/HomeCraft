// License keys: signing, verification, tampering, expiry, and the Node scripts.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import {
  base64urlDecode,
  base64urlEncode,
  decodeLicenseKey,
  isExpired,
  maskEmail,
  normalizeKey,
  sameText,
  signLicense,
  verifyLicenseKey,
  type LicensePayload,
} from './license';
import { LICENSE_PUBLIC_KEY } from './public-key';

const subtle = globalThis.crypto.subtle;

async function keyPair(): Promise<{ priv: JsonWebKey; pub: JsonWebKey }> {
  const kp = (await subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify'])) as CryptoKeyPair;
  return { priv: await subtle.exportKey('jwk', kp.privateKey), pub: await subtle.exportKey('jwk', kp.publicKey) };
}

const PAYLOAD: LicensePayload = { id: 'LIC-TEST0001', name: 'Jane Doe', email: 'jane@example.com', edition: 'Pro', issued: '2026-10-01' };
const NOW = new Date('2026-10-11T12:00:00Z');

let A: { priv: JsonWebKey; pub: JsonWebKey };
let B: { priv: JsonWebKey; pub: JsonWebKey };
let tmp = '';

beforeAll(async () => {
  A = await keyPair();
  B = await keyPair();
  tmp = mkdtempSync(join(tmpdir(), 'o3hd-license-'));
});

afterAll(() => {
  if (tmp) rmSync(tmp, { recursive: true, force: true });
});

describe('base64url', () => {
  it('round-trips bytes without padding', () => {
    for (const n of [0, 1, 2, 3, 4, 31, 64, 255]) {
      const bytes = new Uint8Array(n).map((_, i) => (i * 37 + n) & 255);
      const s = base64urlEncode(bytes);
      expect(s).toMatch(/^[A-Za-z0-9_-]*$/);
      expect([...base64urlDecode(s)]).toEqual([...bytes]);
    }
    expect(() => base64urlDecode('abc+/=')).toThrow();
  });
});

describe('license keys', () => {
  it('signs and verifies', async () => {
    const key = await signLicense(PAYLOAD, A.priv);
    expect(key.split('.')).toHaveLength(2);
    expect(decodeLicenseKey(key)).toEqual(PAYLOAD);
    const r = await verifyLicenseKey(key, A.pub, NOW);
    expect(r).toEqual({ ok: true, payload: PAYLOAD });
  });

  it('accepts keys pasted with line breaks and spaces', async () => {
    const key = await signLicense(PAYLOAD, A.priv);
    const wrapped = `  ${key.slice(0, 40)}\n${key.slice(40, 90)}\r\n ${key.slice(90)}  `;
    expect(normalizeKey(wrapped)).toBe(key);
    expect((await verifyLicenseKey(wrapped, A.pub, NOW)).ok).toBe(true);
  });

  it('rejects a key signed by another key pair', async () => {
    const key = await signLicense(PAYLOAD, B.priv);
    const r = await verifyLicenseKey(key, A.pub, NOW);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.code).toBe('signature');
  });

  it('rejects a tampered payload or signature', async () => {
    const key = await signLicense(PAYLOAD, A.priv);
    const [, sig] = key.split('.');
    const forged = base64urlEncode(new TextEncoder().encode(JSON.stringify({ ...PAYLOAD, edition: 'Educational' })));
    const r1 = await verifyLicenseKey(`${forged}.${sig}`, A.pub, NOW);
    expect(r1.ok).toBe(false);
    if (!r1.ok) expect(r1.code).toBe('signature');
    const flipped = sig.slice(0, 10) + (sig[10] === 'A' ? 'B' : 'A') + sig.slice(11);
    const r2 = await verifyLicenseKey(`${key.split('.')[0]}.${flipped}`, A.pub, NOW);
    expect(r2.ok).toBe(false);
  });

  it('reports expired keys with their payload', async () => {
    const key = await signLicense({ ...PAYLOAD, expires: '2026-09-30' }, A.priv);
    const r = await verifyLicenseKey(key, A.pub, NOW);
    expect(r.ok).toBe(false);
    if (!r.ok) {
      expect(r.code).toBe('expired');
      expect(r.payload?.name).toBe('Jane Doe');
    }
    // Valid through the whole of its last day (UTC).
    expect(isExpired({ expires: '2026-10-11' }, NOW)).toBe(false);
    expect(isExpired({ expires: '2026-10-10' }, NOW)).toBe(true);
    expect(isExpired({}, NOW)).toBe(false);
  });

  it('rejects malformed keys', async () => {
    for (const bad of ['', 'hello', 'a.b.c', 'eyJmb28iOjF9.AAAA', '!!!.???']) {
      const r = await verifyLicenseKey(bad, A.pub, NOW);
      expect(r.ok).toBe(false);
      if (!r.ok) expect(r.code).toBe('format');
    }
    // A well-formed key whose payload lacks fields.
    const head = base64urlEncode(new TextEncoder().encode(JSON.stringify({ id: 'x', name: 'y' })));
    expect(decodeLicenseKey(`${head}.AAAA`)).toBeNull();
  });

  it('compares names/emails loosely and masks emails', () => {
    expect(sameText(' Jane  DOE ', 'jane doe')).toBe(true);
    expect(sameText('jane@example.com', 'JANE@Example.com')).toBe(true);
    expect(sameText('Jane', 'John')).toBe(false);
    expect(maskEmail('jane@example.com')).toBe('j•••@example.com');
  });

  it('has a usable embedded public key', async () => {
    expect(LICENSE_PUBLIC_KEY).toMatchObject({ kty: 'EC', crv: 'P-256' });
    expect((LICENSE_PUBLIC_KEY as { d?: string }).d).toBeUndefined();
    const imported = await subtle.importKey('jwk', { kty: 'EC', crv: 'P-256', x: LICENSE_PUBLIC_KEY.x, y: LICENSE_PUBLIC_KEY.y }, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
    expect(imported.type).toBe('public');
  });
});

describe('license scripts', () => {
  const root = resolve(__dirname, '../../..');
  const node = process.execPath;

  it('keygen writes a private JWK and prints the matching public JWK', () => {
    const out = join(tmp, 'priv.json');
    const printed = execFileSync(node, [join(root, 'scripts/license-keygen.mjs'), '--out', out], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    const pub = JSON.parse(printed);
    const priv = JSON.parse(readFileSync(out, 'utf8'));
    expect(priv.d).toBeTruthy();
    expect(pub.d).toBeUndefined();
    expect([pub.x, pub.y]).toEqual([priv.x, priv.y]);
    // Refuses to overwrite without --force.
    expect(() => execFileSync(node, [join(root, 'scripts/license-keygen.mjs'), '--out', out], { stdio: 'pipe' })).toThrow();
  });

  it('issue produces keys the app verifies', async () => {
    const keyFile = join(tmp, 'a.json');
    writeFileSync(keyFile, JSON.stringify(A.priv));
    const key = execFileSync(
      node,
      [join(root, 'scripts/license-issue.mjs'), '--name', 'Ana Silva', '--email', 'ana@example.org', '--edition', 'educational', '--expires', '2030-06-30', '--id', 'LIC-EDU1', '--key', keyFile],
      { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] },
    ).trim();
    const r = await verifyLicenseKey(key, A.pub, NOW);
    expect(r).toEqual({
      ok: true,
      payload: { id: 'LIC-EDU1', name: 'Ana Silva', email: 'ana@example.org', edition: 'Educational', issued: new Date().toISOString().slice(0, 10), expires: '2030-06-30' },
    });
    expect((await verifyLicenseKey(key, B.pub, NOW)).ok).toBe(false);
  });
});
