// IFC GlobalIds: a 128-bit UUID written as 22 characters of IFC's own
// base-64 alphabet (2 bits in the first character, 6 bits in each of the
// other 21). Exported GlobalIds are derived from a per-plan seed and the
// entity id, so exporting the same plan twice gives the same ids (BIM tools
// can then match revisions); random ones come from crypto.randomUUID.

const ALPHABET = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$';

const HEX32 = /^[0-9a-f]{32}$/;

/** Compress a UUID ("3f2504e0-4f89-11d3-9a0c-0305e82c3301", with or without dashes/braces) to a 22-char IFC GlobalId. */
export function compressGuid(uuid: string): string {
  const hex = uuid.replace(/[{}-]/g, '').toLowerCase();
  if (!HEX32.test(hex)) throw new Error(`Not a UUID: ${uuid}`);
  let n = BigInt(`0x${hex}`);
  const out: string[] = new Array(22);
  for (let i = 21; i >= 0; i--) {
    out[i] = ALPHABET[Number(n & 63n)];
    n >>= 6n;
  }
  return out.join('');
}

/** Expand a 22-char IFC GlobalId back to a lower-case dashed UUID. */
export function expandGuid(id: string): string {
  if (!isIfcGuid(id)) throw new Error(`Not an IFC GlobalId: ${id}`);
  let n = 0n;
  for (const ch of id) n = (n << 6n) | BigInt(ALPHABET.indexOf(ch));
  const hex = n.toString(16).padStart(32, '0');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** A syntactically valid IFC GlobalId (22 chars of the IFC alphabet, first char 0-3). */
export function isIfcGuid(id: unknown): id is string {
  if (typeof id !== 'string' || id.length !== 22) return false;
  if (!'0123'.includes(id[0])) return false;
  for (const ch of id) if (!ALPHABET.includes(ch)) return false;
  return true;
}

function hex8(n: number): string {
  return (n >>> 0).toString(16).padStart(8, '0');
}

/** 128-bit non-cryptographic hash (cyrb128) of a string, as 32 hex digits. */
export function hash128(text: string): string {
  let h1 = 1779033703;
  let h2 = 3144134277;
  let h3 = 1013904242;
  let h4 = 2773480762;
  for (let i = 0; i < text.length; i++) {
    const k = text.charCodeAt(i);
    h1 = h2 ^ Math.imul(h1 ^ k, 597399067);
    h2 = h3 ^ Math.imul(h2 ^ k, 2869860233);
    h3 = h4 ^ Math.imul(h3 ^ k, 951274213);
    h4 = h1 ^ Math.imul(h4 ^ k, 2716044179);
  }
  h1 = Math.imul(h3 ^ (h1 >>> 18), 597399067);
  h2 = Math.imul(h4 ^ (h2 >>> 22), 2869860233);
  h3 = Math.imul(h1 ^ (h3 >>> 17), 951274213);
  h4 = Math.imul(h2 ^ (h4 >>> 19), 2716044179);
  h1 ^= h2 ^ h3 ^ h4;
  h2 ^= h1;
  h3 ^= h1;
  h4 ^= h1;
  return hex8(h1) + hex8(h2) + hex8(h3) + hex8(h4);
}

/** Format 32 hex digits as a version-5-style UUID (version and variant bits set). */
function asUuid(hex: string): string {
  const h = hex.split('');
  h[12] = '5';
  h[16] = ((parseInt(h[16], 16) & 0x3) | 0x8).toString(16);
  const s = h.join('');
  return `${s.slice(0, 8)}-${s.slice(8, 12)}-${s.slice(12, 16)}-${s.slice(16, 20)}-${s.slice(20)}`;
}

/** A stable UUID for a name within a seed (same inputs, same UUID). */
export function nameUuid(seed: string, name: string): string {
  return asUuid(hash128(`${seed}\u0000${name}`));
}

/** A random UUID (v4). */
export function randomUuid(): string {
  const c = (globalThis as { crypto?: Crypto }).crypto;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  const bytes = new Uint8Array(16);
  if (c && typeof c.getRandomValues === 'function') c.getRandomValues(bytes);
  else for (let i = 0; i < 16; i++) bytes[i] = Math.floor(Math.random() * 256);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/**
 * Hands out unique GlobalIds for one export: an entity's stored id when it
 * has a valid one not used yet (split or copied walls share theirs), else
 * one derived from the seed and a name.
 */
export class GuidSource {
  private used = new Set<string>();
  constructor(private seed: string) {}

  /** GlobalId for `name` (e.g. "wall:w12"), preferring `stored` if valid and unused. */
  get(name: string, stored?: unknown): string {
    if (isIfcGuid(stored) && !this.used.has(stored)) {
      this.used.add(stored);
      return stored;
    }
    let id = compressGuid(nameUuid(this.seed, name));
    for (let i = 1; this.used.has(id); i++) id = compressGuid(nameUuid(this.seed, `${name}#${i}`));
    this.used.add(id);
    return id;
  }
}
