# Licensing and activation

Open 3D House Designer can be activated with an offline license key. Nothing
in the app is ever disabled without one: an unlicensed copy runs as the
**community edition** with every feature. A license shows the owner in
**Help › About** and lets other features read it (`isLicensed()`,
`licenseInfo()`, `onLicenseChange()` from `src/features/licensing`), for
example to show a badge. Keys are checked entirely offline; nothing is sent
anywhere.

## For users

- **Account › Activate Full Version…** asks for your name, email address and
  license key. The key is checked as you paste it, and the name and email fill
  in from the key. Activation is stored in your preferences on this computer.
- **Account › Purchase…** lists the editions and links to the store page
  (`PURCHASE_URL` in `src/features/licensing/product.ts`; set it to the real
  store before a release). The desktop app copies the link when it cannot
  open a browser.
- **Help › About Open 3D House Designer** shows the version (from
  `package.json`) and build, and *Licensed to …* with the edition and expiry,
  or *Community edition — unlicensed* with a **Purchase…** button. From there
  you can change the license or **Deactivate** it (for example before moving
  to a new computer). An expired license keeps working as the community
  edition.

## Key format

```
key = base64url(JSON payload) + "." + base64url(signature)
```

- The payload is JSON:
  `{ "id": "LIC-…", "name": "Jane Doe", "email": "jane@example.com", "edition": "Personal" | "Pro" | "Educational", "issued": "2026-10-11", "expires"?: "2027-12-31" }`.
  `expires` is the last valid day (UTC); absent means perpetual.
- The signature is ECDSA on curve P-256 with SHA-256, in the IEEE P1363
  form WebCrypto produces (64 bytes, r‖s), computed over the ASCII bytes of
  the first part of the key exactly as it appears (the base64url text, not
  re-serialized JSON).
- base64url uses `-` and `_` and no `=` padding. Whitespace in a pasted key is
  ignored.
- The app verifies with WebCrypto (`crypto.subtle`) against the public JWK in
  `src/features/licensing/public-key.ts`. Activation also requires the email
  (and, if entered, the name) to match the key, case-insensitively.

## Issuing keys

Two Node scripts (Node 18+, no dependencies) manage keys:

```sh
# Once: create the signing key pair.
node scripts/license-keygen.mjs --write-public
#   writes the PRIVATE key to license-private-key.json (git-ignored),
#   prints the public JWK and, with --write-public, updates
#   src/features/licensing/public-key.ts

# For each customer:
node scripts/license-issue.mjs --name "Jane Doe" --email jane@example.com --edition Pro
node scripts/license-issue.mjs --name "Sam Lee" --email sam@school.edu --edition Educational --expires 2027-06-30
#   options: --issued YYYY-MM-DD (default today), --id LIC-… (default random),
#            --key path/to/private.json (default license-private-key.json)
```

`license-issue.mjs` verifies every key it signs before printing it.

## Keeping the private key safe

- `license-private-key.json` is listed in `.gitignore`. **Never commit it**,
  never put it in the app, a build or a release artifact.
- Keep an offline backup (a password manager or an encrypted drive). If it is
  lost, no new keys can be issued for the current public key.
- If it leaks, generate a new pair (`license-keygen.mjs --force
  --write-public`), ship a release with the new public key and re-issue keys
  to customers: every key signed with the old pair stops verifying.
- `keygen` refuses to overwrite an existing private key unless `--force` is
  given.

The key pair committed with the current `public-key.ts` is a development pair
(key id in the `kid` field). Generate the production pair on a trusted machine
before the first release and keep its private half out of the repository.

## Tests

`src/features/licensing/license.test.ts` signs and verifies with throw-away
key pairs, checks tampered, foreign, expired and malformed keys, and runs
both scripts against a temporary key to make sure the scripts and the app
agree on the format.
