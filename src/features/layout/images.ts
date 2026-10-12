// data: URL decoding and JPEG header parsing (size and colour components),
// for embedding images in PDFs (DCTDecode) and laying them out. Pure.

const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
const LOOKUP = (() => {
  const t = new Int16Array(256).fill(-1);
  for (let i = 0; i < B64.length; i++) t[B64.charCodeAt(i)] = i;
  t['-'.charCodeAt(0)] = 62;
  t['_'.charCodeAt(0)] = 63;
  return t;
})();

/** Decode base64 (ignores whitespace and padding). */
export function base64ToBytes(b64: string): Uint8Array {
  const out = new Uint8Array(Math.floor((b64.length * 3) / 4) + 3);
  let n = 0;
  let buf = 0;
  let bits = 0;
  for (let i = 0; i < b64.length; i++) {
    const v = LOOKUP[b64.charCodeAt(i) & 0xff];
    if (v < 0) continue;
    buf = (buf << 6) | v;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out[n++] = (buf >> bits) & 0xff;
    }
  }
  return out.subarray(0, n);
}

export function bytesToBase64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i];
    const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
    const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
    s += B64[a >> 2] + B64[((a & 3) << 4) | (b >> 4)] + (i + 1 < bytes.length ? B64[((b & 15) << 2) | (c >> 6)] : '=') + (i + 2 < bytes.length ? B64[c & 63] : '=');
  }
  return s;
}

export interface DataUrl {
  mime: string;
  bytes: Uint8Array;
}

/** Decode a base64 data: URL (null for anything else). `maxChars` decodes only a prefix (for headers). */
export function decodeDataUrl(url: string, maxChars = Infinity): DataUrl | null {
  const m = /^data:([^;,]*)(;[^,]*)?,/.exec(url.slice(0, 200));
  if (!m || !(m[2] ?? '').includes('base64')) return null;
  const start = m[0].length;
  const body = Number.isFinite(maxChars) ? url.slice(start, start + Math.floor(maxChars / 4) * 4) : url.slice(start);
  return { mime: m[1].toLowerCase() || 'application/octet-stream', bytes: base64ToBytes(body) };
}

export function isJpegDataUrl(url: string): boolean {
  return /^data:image\/(jpeg|jpg)[;,]/i.test(url);
}

export interface JpegInfo {
  width: number;
  height: number;
  /** 1 = grey, 3 = RGB (YCbCr), 4 = CMYK. */
  components: number;
}

/** Read a JPEG's frame header (SOFn marker). Null if the data isn't a readable JPEG. */
export function jpegInfo(b: Uint8Array): JpegInfo | null {
  if (b.length < 4 || b[0] !== 0xff || b[1] !== 0xd8) return null;
  let i = 2;
  while (i + 3 < b.length) {
    if (b[i] !== 0xff) {
      i += 1;
      continue;
    }
    const marker = b[i + 1];
    if (marker === 0xff) {
      i += 1;
      continue;
    }
    if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) {
      i += 2;
      continue;
    }
    const len = (b[i + 2] << 8) | b[i + 3];
    const isSof = marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc;
    if (isSof) {
      if (i + 9 >= b.length) return null;
      const height = (b[i + 5] << 8) | b[i + 6];
      const width = (b[i + 7] << 8) | b[i + 8];
      const components = b[i + 9];
      return width > 0 && height > 0 ? { width, height, components } : null;
    }
    if (marker === 0xd9 || marker === 0xda) return null;
    i += 2 + len;
  }
  return null;
}

/** Pixel size of a JPEG data URL from its header (decodes only the start). */
export function jpegDataUrlSize(url: string): { w: number; h: number } | null {
  if (!isJpegDataUrl(url)) return null;
  for (const chars of [65536, Infinity]) {
    const d = decodeDataUrl(url, chars);
    const info = d && jpegInfo(d.bytes);
    if (info) return { w: info.width, h: info.height };
  }
  return null;
}
