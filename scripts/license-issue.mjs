#!/usr/bin/env node
// Issue (sign) an Open 3D House Designer license key (see docs/LICENSING.md).
//
//   node scripts/license-issue.mjs --name "Jane Doe" --email jane@example.com --edition Pro
//        [--expires 2027-12-31] [--issued 2026-10-11] [--id LIC-ABC123] [--key license-private-key.json]
//
// Prints the license key: base64url(JSON payload) + "." + base64url(ECDSA P-256
// SHA-256 signature over the first part). The key is verified with the public
// half of the key pair before it is printed.

import { webcrypto, randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const EDITIONS = ['Personal', 'Pro', 'Educational'];
const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const fail = (msg) => {
  console.error(msg);
  process.exit(1);
};

if (args.includes('--help') || args.includes('-h') || !args.length) {
  console.log(
    'Usage: node scripts/license-issue.mjs --name "Jane Doe" --email jane@example.com --edition Personal|Pro|Educational [--expires YYYY-MM-DD] [--issued YYYY-MM-DD] [--id ID] [--key license-private-key.json]',
  );
  process.exit(args.length ? 0 : 1);
}

const name = opt('--name')?.trim();
const email = opt('--email')?.trim();
const editionArg = opt('--edition') ?? 'Personal';
const edition = EDITIONS.find((e) => e.toLowerCase() === editionArg.toLowerCase());
const isDate = (s) => /^\d{4}-\d{2}-\d{2}$/.test(s) && Number.isFinite(Date.parse(s));
const issued = opt('--issued') ?? new Date().toISOString().slice(0, 10);
const expires = opt('--expires');
if (!name) fail('--name is required.');
if (!email || !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) fail('--email must be an email address.');
if (!edition) fail(`--edition must be one of ${EDITIONS.join(', ')}.`);
if (!isDate(issued)) fail('--issued must be a date like 2026-10-11.');
if (expires !== undefined && !isDate(expires)) fail('--expires must be a date like 2027-12-31.');

const ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
const id = opt('--id') ?? `LIC-${[...randomBytes(8)].map((b) => ALPHABET[b % ALPHABET.length]).join('')}`;

const keyFile = resolve(opt('--key') ?? 'license-private-key.json');
let jwk;
try {
  jwk = JSON.parse(readFileSync(keyFile, 'utf8'));
} catch {
  fail(`Can't read the private key ${keyFile}. Create one with: node scripts/license-keygen.mjs`);
}
if (!jwk.d) fail(`${keyFile} is not a private key.`);

const subtle = webcrypto.subtle;
const algo = { name: 'ECDSA', namedCurve: 'P-256' };
const priv = await subtle.importKey('jwk', { kty: jwk.kty, crv: jwk.crv, x: jwk.x, y: jwk.y, d: jwk.d }, algo, false, ['sign']);
const pub = await subtle.importKey('jwk', { kty: jwk.kty, crv: jwk.crv, x: jwk.x, y: jwk.y }, algo, false, ['verify']);

const payload = { id, name, email, edition, issued };
if (expires) payload.expires = expires;
const head = Buffer.from(JSON.stringify(payload), 'utf8').toString('base64url');
const sig = Buffer.from(await subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, priv, Buffer.from(head, 'ascii')));
const key = `${head}.${sig.toString('base64url')}`;

const ok = await subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, pub, sig, Buffer.from(head, 'ascii'));
if (!ok) fail('Self-check failed: the signature does not verify.');

console.error(`${edition} license ${id} for ${name} <${email}>, issued ${issued}${expires ? `, expires ${expires}` : ', perpetual'}${jwk.kid ? ` (signing key ${jwk.kid})` : ''}:`);
console.log(key);
