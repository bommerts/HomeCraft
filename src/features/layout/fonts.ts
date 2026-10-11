// Helvetica / Helvetica-Bold metrics (the PDF base-14 fonts; Arial shares
// them, so the on-screen SVG preview measures the same), WinAnsi encoding
// for PDF strings, and text measuring / wrapping. Pure.

// Advance widths (1/1000 em) for character codes 32..126.
// prettier-ignore
const REGULAR = [
  278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
  556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
  1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
  667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
  333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
  556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
// prettier-ignore
const BOLD = [
  278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278,
  556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
  975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
  667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
  333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611,
  611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

// Widths of WinAnsi codes above 127 that labels commonly use: [regular, bold].
const EXTRA: Record<number, [number, number]> = {
  0x80: [556, 556], // €
  0x85: [1000, 1000], // …
  0x91: [222, 278], // ‘
  0x92: [222, 278], // ’
  0x93: [333, 500], // “
  0x94: [333, 500], // ”
  0x95: [350, 350], // •
  0x96: [556, 556], // –
  0x97: [1000, 1000], // —
  0x99: [1000, 1000], // ™
  0xa0: [278, 278],
  0xa9: [737, 737], // ©
  0xae: [737, 737], // ®
  0xb0: [400, 400], // °
  0xb1: [584, 584], // ±
  0xb2: [333, 333], // ²
  0xb3: [333, 333], // ³
  0xb5: [556, 611], // µ
  0xb7: [278, 278], // ·
  0xbc: [834, 834], // ¼
  0xbd: [834, 834], // ½
  0xbe: [834, 834], // ¾
  0xd7: [584, 584], // ×
  0xf7: [584, 584], // ÷
};

// Unicode -> WinAnsi (cp1252) for the 0x80..0x9f block and a few look-alikes.
const UNI_TO_WIN: Record<number, number> = {
  0x20ac: 0x80,
  0x201a: 0x82,
  0x0192: 0x83,
  0x201e: 0x84,
  0x2026: 0x85,
  0x2020: 0x86,
  0x2021: 0x87,
  0x02c6: 0x88,
  0x2030: 0x89,
  0x0160: 0x8a,
  0x2039: 0x8b,
  0x0152: 0x8c,
  0x017d: 0x8e,
  0x2018: 0x91,
  0x2019: 0x92,
  0x201c: 0x93,
  0x201d: 0x94,
  0x2022: 0x95,
  0x2013: 0x96,
  0x2014: 0x97,
  0x02dc: 0x98,
  0x2122: 0x99,
  0x0161: 0x9a,
  0x203a: 0x9b,
  0x0153: 0x9c,
  0x017e: 0x9e,
  0x0178: 0x9f,
  // Look-alikes that WinAnsi lacks.
  0x2032: 0x27, // prime -> '
  0x2033: 0x22, // double prime -> "
  0x2212: 0x2d, // minus -> -
  0x2010: 0x2d,
  0x2011: 0x2d,
  0x00a0: 0xa0,
  0x2009: 0x20,
  0x202f: 0x20,
};

/** Encode text as WinAnsi byte codes (unsupported characters become '?'). */
export function toWinAnsi(text: string): number[] {
  const out: number[] = [];
  for (const ch of text) {
    const cp = ch.codePointAt(0)!;
    if (cp === 9) out.push(0x20);
    else if (cp >= 0x20 && cp <= 0x7e) out.push(cp);
    else if (UNI_TO_WIN[cp] !== undefined) out.push(UNI_TO_WIN[cp]);
    else if (cp >= 0xa0 && cp <= 0xff) out.push(cp);
    else out.push(0x3f);
  }
  return out;
}

/** Advance width of a WinAnsi code in 1/1000 em. */
export function codeWidth(code: number, bold = false): number {
  if (code >= 32 && code <= 126) return (bold ? BOLD : REGULAR)[code - 32];
  const e = EXTRA[code];
  if (e) return bold ? e[1] : e[0];
  if (code >= 0xc0 && code <= 0xde) return 722; // accented capitals
  if (code >= 0xdf) return bold ? 611 : 556; // accented lower case
  return 556;
}

/** Width of a single line of text at a font size (same unit as size). */
export function textWidth(text: string, size: number, bold = false): number {
  let w = 0;
  for (const c of toWinAnsi(text)) w += codeWidth(c, bold);
  return (w / 1000) * size;
}

/** Cap height and descent of Helvetica, in em. */
export const CAP_HEIGHT = 0.718;
export const DESCENT = 0.207;

/**
 * Break text into lines no wider than maxWidth (explicit newlines kept;
 * words longer than a line are broken).
 */
export function wrapText(text: string, maxWidth: number, size: number, bold = false): string[] {
  const out: string[] = [];
  for (const para of text.replace(/\r\n?/g, '\n').split('\n')) {
    const words = para.split(/ +/);
    let line = '';
    const push = (): void => {
      out.push(line);
      line = '';
    };
    for (const raw of words) {
      let word = raw;
      const cand = line ? `${line} ${word}` : word;
      if (textWidth(cand, size, bold) <= maxWidth || (!line && word.length <= 1)) {
        line = cand;
        continue;
      }
      if (line) push();
      // Break words that are wider than a whole line.
      while (textWidth(word, size, bold) > maxWidth && word.length > 1) {
        let n = word.length - 1;
        while (n > 1 && textWidth(word.slice(0, n), size, bold) > maxWidth) n -= 1;
        out.push(word.slice(0, n));
        word = word.slice(n);
      }
      line = word;
    }
    push();
  }
  return out;
}

/** The largest size ≤ size (but ≥ min) at which a single line fits maxWidth. */
export function fitSize(text: string, maxWidth: number, size: number, bold = false, min = size * 0.5): number {
  const w = textWidth(text, size, bold);
  if (w <= maxWidth || w <= 0) return size;
  return Math.max(min, (size * maxWidth) / w);
}
