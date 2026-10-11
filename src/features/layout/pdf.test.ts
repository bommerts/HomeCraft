import { describe, expect, it } from 'vitest';
import { BLACK } from './color';
import type { El } from './elements';
import { bytesToBase64 } from './images';
import { buildPdf, num, pdfString } from './pdf';

const latin1 = (b: Uint8Array): string => {
  let s = '';
  for (let i = 0; i < b.length; i++) s += String.fromCharCode(b[i]);
  return s;
};

/** A tiny fake JPEG: SOI, an APP0 segment and a baseline SOF0 frame header (enough for DCTDecode metadata). */
function fakeJpeg(w: number, h: number): Uint8Array {
  return new Uint8Array([
    0xff, 0xd8, // SOI
    0xff, 0xe0, 0x00, 0x06, 0x4a, 0x46, 0x49, 0x46, // APP0 "JFIF" (length 6)
    0xff, 0xc0, 0x00, 0x11, 0x08, h >> 8, h & 0xff, w >> 8, w & 0xff, 0x03, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, // SOF0
    0xff, 0xd9, // EOI
  ]);
}

const page = (els: El[], w = 11, h = 8.5) => ({ w, h, elements: els });

describe('PDF writer', () => {
  it('writes a header, objects at the offsets in the xref table, and a trailer', async () => {
    const bytes = await buildPdf(
      [
        page([
          { t: 'path', segs: [{ k: 'M', x: 1, y: 1 }, { k: 'L', x: 4, y: 3 }], stroke: { color: BLACK, width: 0.01, dash: [0.05, 0.03] } },
          { t: 'text', x: 2, y: 2, text: 'FIRST FLOOR PLAN (A)', size: 12 / 72, bold: true, color: BLACK, align: 'center' },
        ]),
        page([], 36, 24),
      ],
      { title: 'Test', creationDate: new Date(Date.UTC(2026, 0, 2, 3, 4, 5)) },
    );
    const s = latin1(bytes);
    expect(s.startsWith('%PDF-1.4\n')).toBe(true);
    expect(s.trimEnd().endsWith('%%EOF')).toBe(true);
    // startxref points at the xref keyword.
    const sx = /startxref\n(\d+)\n%%EOF/.exec(s)!;
    const xrefAt = Number(sx[1]);
    expect(s.slice(xrefAt, xrefAt + 4)).toBe('xref');
    // Every in-use entry points at "<n> 0 obj".
    const head = /xref\n0 (\d+)\n/.exec(s.slice(xrefAt))!;
    const count = Number(head[1]);
    const entries = s.slice(xrefAt + head[0].length).split('\r\n').slice(0, count);
    expect(entries[0]).toBe('0000000000 65535 f');
    for (let i = 1; i < count; i++) {
      expect(entries[i]).toMatch(/^\d{10} 00000 n$/);
      const off = Number(entries[i].slice(0, 10));
      expect(s.slice(off, off + `${i} 0 obj`.length)).toBe(`${i} 0 obj`);
    }
    // Each xref line is exactly 20 bytes.
    expect(s.slice(xrefAt).includes('0000000000 65535 f\r\n')).toBe(true);
    const trailer = /trailer\n<< \/Size (\d+) \/Root (\d+) 0 R \/Info (\d+) 0 R >>/.exec(s)!;
    expect(Number(trailer[1])).toBe(count);
    expect(s).toContain(`${trailer[2]} 0 obj\n<< /Type /Catalog`);
    // Two pages sized in points.
    expect(s).toContain('/Count 2');
    expect(s).toContain('/MediaBox [0 0 792 612]');
    expect(s).toContain('/MediaBox [0 0 2592 1728]');
    expect(s).toContain('/BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding');
    expect(s).toContain('/Title (Test)');
    expect(s).toContain('/CreationDate (D:20260102030405Z)');
  });

  it('draws paths with y flipped, dashes, and stream lengths that match', async () => {
    const s = latin1(
      await buildPdf([
        page([{ t: 'path', segs: [{ k: 'M', x: 1, y: 1 }, { k: 'L', x: 4, y: 3 }], stroke: { color: BLACK, width: 0.01, dash: [0.05, 0.03] } }]),
      ]),
    );
    expect(s).toContain('72 540 m\n288 396 l\nS');
    expect(s).toContain('[3.6 2.16] 0 d');
    const m = /<< \/Length (\d+) >>\nstream\n/.exec(s)!;
    const start = m.index + m[0].length;
    const end = s.indexOf('\nendstream', start);
    expect(end - start).toBe(Number(m[1]));
  });

  it('aligns and escapes text, rotates it, and uses alpha states', async () => {
    const s = latin1(
      await buildPdf([
        page([
          { t: 'text', x: 5, y: 2, text: 'a(b)\\ 12′ × 3°', size: 10 / 72, color: { r: 255, g: 0, b: 0, a: 0.5 }, align: 'right', angle: Math.PI / 2 },
          { t: 'path', segs: [{ k: 'M', x: 0, y: 0 }, { k: 'L', x: 1, y: 0 }, { k: 'L', x: 1, y: 1 }, { k: 'Z' }], fill: { r: 0, g: 0, b: 255, a: 0.25 } },
        ]),
      ]),
    );
    expect(s).toContain("(a\\(b\\)\\\\ 12' \\327 3\\260) Tj");
    expect(s).toContain('1 0 0 rg');
    // Rotated a quarter turn clockwise on the page: text matrix [0 -1 1 0 ...].
    expect(s).toMatch(/BT \/F1 10 Tf 0 -1 1 0 [\d.]+ [\d.]+ Tm/);
    expect(s).toMatch(/\/ExtGState << \/GS1 \d+ 0 R \/GS2 \d+ 0 R >>/);
    expect(s).toContain('/ca 0.25 /CA 1');
    expect(s).toContain('f\nQ');
  });

  it('embeds JPEG images with DCTDecode and their pixel size', async () => {
    const jpg = fakeJpeg(640, 480);
    const src = `data:image/jpeg;base64,${bytesToBase64(jpg)}`;
    const s = latin1(
      await buildPdf([
        page([
          { t: 'group', dx: 1, dy: 1, clip: { x: 0, y: 0, w: 4, h: 3 }, children: [{ t: 'image', x: 0, y: 0, w: 4, h: 3, src }] },
          { t: 'image', x: 5, y: 5, w: 2, h: 1.5, src },
        ]),
      ]),
    );
    expect(s).toContain('/Subtype /Image /Width 640 /Height 480 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode');
    // One image object shared by both placements.
    expect(s.match(/\/Subtype \/Image/g)!.length).toBe(1);
    expect(s).toContain('/XObject << /Im1');
    // Clip rectangle (bottom-left corner in points) then the image matrix.
    expect(s).toContain('72 324 288 216 re W n');
    expect(s).toContain('288 0 0 216 72 324 cm /Im1 Do');
    expect(s).toContain(`/Length ${jpg.length} >>`);
  });

  it('formats numbers compactly', () => {
    expect(num(1.23456)).toBe('1.235');
    expect(num(-0.0001)).toBe('0');
    expect(num(72)).toBe('72');
    expect(num(0.5)).toBe('0.5');
    expect(pdfString('ok')).toBe('(ok)');
  });

  it('compresses content streams with an injected deflate', async () => {
    const s = latin1(await buildPdf([page([])], { deflate: async (b) => new Uint8Array([1, 2, 3, b.length & 0xff]) }));
    expect(s).toContain('<< /Filter /FlateDecode /Length 4 >>');
  });
});
