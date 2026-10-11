// A small self-contained PDF 1.4 writer for layout sheets: one page per
// sheet sized to the paper, vector paths (stroke/fill/dash/caps/joins, even-
// odd fills, alpha via ExtGState), rectangular clipping, base-14 Helvetica
// text (regular/bold/oblique, WinAnsi, rotation, alignment from AFM widths)
// and JPEG images (DCTDecode). Content streams can be Flate-compressed
// through an injected compressor. Pure: output is a Uint8Array.

import type { Rgba } from './color';
import type { El, Seg, StrokeStyle } from './elements';
import { textWidth, toWinAnsi } from './fonts';
import { decodeDataUrl, jpegInfo } from './images';

export interface PdfPage {
  /** Page size in inches. */
  w: number;
  h: number;
  elements: El[];
}

export interface PdfOptions {
  title?: string;
  author?: string;
  subject?: string;
  creationDate?: Date;
  /** zlib (RFC 1950) compressor for content streams, e.g. CompressionStream('deflate'). */
  deflate?: (data: Uint8Array) => Promise<Uint8Array>;
}

const K = 72;

/** Number formatting for PDF operators: ≤ 3 decimals, no exponent, no -0. */
export function num(v: number): string {
  if (!Number.isFinite(v)) return '0';
  const r = Math.round(v * 1000) / 1000;
  if (Object.is(r, -0) || r === 0) return '0';
  let s = r.toFixed(3);
  s = s.replace(/\.?0+$/, '');
  return s;
}

/** A PDF literal string from WinAnsi codes: ( ) \ escaped, bytes ≥ 128 as octal. */
export function pdfString(text: string): string {
  let s = '(';
  for (const c of toWinAnsi(text)) {
    if (c === 0x28 || c === 0x29 || c === 0x5c) s += `\\${String.fromCharCode(c)}`;
    else if (c < 0x20 || c > 0x7e) s += `\\${c.toString(8).padStart(3, '0')}`;
    else s += String.fromCharCode(c);
  }
  return `${s})`;
}

/** A PDF text string for the document info dictionary (ASCII-safe). */
function infoString(text: string): string {
  return pdfString(text);
}

function latin1(s: string): Uint8Array {
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i) & 0xff;
  return out;
}

function pdfDate(d: Date): string {
  const z = (n: number, w = 2): string => String(n).padStart(w, '0');
  return `D:${z(d.getUTCFullYear(), 4)}${z(d.getUTCMonth() + 1)}${z(d.getUTCDate())}${z(d.getUTCHours())}${z(d.getUTCMinutes())}${z(d.getUTCSeconds())}Z`;
}

const FONTS = [
  { key: 'F1', base: 'Helvetica' },
  { key: 'F2', base: 'Helvetica-Bold' },
  { key: 'F3', base: 'Helvetica-Oblique' },
  { key: 'F4', base: 'Helvetica-BoldOblique' },
];

interface ImageRes {
  key: string;
  bytes: Uint8Array;
  w: number;
  h: number;
  components: number;
}

/** Collects resources shared by all pages (images, alpha states). */
class Resources {
  images = new Map<string, ImageRes | null>();
  alphas = new Map<string, { key: string; fill: number; stroke: number }>();

  image(src: string): ImageRes | null {
    if (this.images.has(src)) return this.images.get(src)!;
    let res: ImageRes | null = null;
    const d = decodeDataUrl(src);
    const info = d && jpegInfo(d.bytes);
    if (d && info && (info.components === 1 || info.components === 3 || info.components === 4)) {
      res = { key: `Im${this.images.size + 1}`, bytes: d.bytes, w: info.width, h: info.height, components: info.components };
    }
    this.images.set(src, res);
    return res;
  }

  alpha(fill: number, stroke: number): string {
    const k = `${num(fill)}|${num(stroke)}`;
    let a = this.alphas.get(k);
    if (!a) {
      a = { key: `GS${this.alphas.size + 1}`, fill, stroke };
      this.alphas.set(k, a);
    }
    return a.key;
  }
}

/** Builds one page's content stream. Coordinates: paper inches, y down -> points, y up. */
function pageContent(page: PdfPage, res: Resources): string {
  const H = page.h;
  const out: string[] = [];
  const X = (x: number): string => num(x * K);
  const Y = (y: number): string => num((H - y) * K);
  const color = (c: Rgba, op: 'rg' | 'RG'): string => `${num(c.r / 255)} ${num(c.g / 255)} ${num(c.b / 255)} ${op}`;

  const pathOps = (segs: Seg[], ox: number, oy: number): string => {
    const ops: string[] = [];
    for (const s of segs) {
      if (s.k === 'M') ops.push(`${X(s.x + ox)} ${Y(s.y + oy)} m`);
      else if (s.k === 'L') ops.push(`${X(s.x + ox)} ${Y(s.y + oy)} l`);
      else if (s.k === 'C') ops.push(`${X(s.x1 + ox)} ${Y(s.y1 + oy)} ${X(s.x2 + ox)} ${Y(s.y2 + oy)} ${X(s.x + ox)} ${Y(s.y + oy)} c`);
      else ops.push('h');
    }
    return ops.join('\n');
  };

  const strokeState = (st: StrokeStyle): string => {
    const cap = st.cap === 'round' ? 1 : st.cap === 'square' ? 2 : 0;
    const join = st.join === 'miter' ? 0 : st.join === 'bevel' ? 2 : 1;
    const dash = st.dash?.length ? `[${st.dash.map((d) => num(d * K)).join(' ')}] 0 d` : '[] 0 d';
    return `${color(st.color, 'RG')} ${num(Math.max(st.width * K, 0.05))} w ${cap} J ${join} j ${dash}`;
  };

  const walk = (els: El[], ox: number, oy: number): void => {
    for (const el of els) {
      switch (el.t) {
        case 'path': {
          if (!el.segs.length || (!el.fill && !el.stroke)) break;
          const fa = el.fill?.a ?? 1;
          const sa = el.stroke?.color.a ?? 1;
          if ((el.fill && fa <= 0) && !el.stroke) break;
          out.push('q');
          if (fa < 1 || sa < 1) out.push(`/${res.alpha(fa, sa)} gs`);
          if (el.fill) out.push(color(el.fill, 'rg'));
          if (el.stroke) out.push(strokeState(el.stroke));
          out.push(pathOps(el.segs, ox, oy));
          const eo = el.evenOdd ? '*' : '';
          out.push(el.fill && el.stroke ? `B${eo}` : el.fill ? `f${eo}` : 'S');
          out.push('Q');
          break;
        }
        case 'text': {
          if (!el.text) break;
          const font = FONTS[(el.bold ? 1 : 0) + (el.italic ? 2 : 0)].key;
          const w = textWidth(el.text, el.size, el.bold);
          const shift = el.align === 'center' ? w / 2 : el.align === 'right' ? w : 0;
          const ang = el.angle ?? 0;
          const cos = Math.cos(ang);
          const sin = Math.sin(ang);
          const x = el.x + ox - cos * shift;
          const y = el.y + oy - sin * shift;
          out.push('q');
          if (el.color.a < 1) out.push(`/${res.alpha(el.color.a, el.color.a)} gs`);
          out.push(color(el.color, 'rg'));
          out.push(`BT /${font} ${num(el.size * K)} Tf ${num(cos)} ${num(-sin)} ${num(sin)} ${num(cos)} ${X(x)} ${Y(y)} Tm ${pdfString(el.text)} Tj ET`);
          out.push('Q');
          break;
        }
        case 'image': {
          const img = res.image(el.src);
          const ang = el.angle ?? 0;
          const cos = Math.cos(ang);
          const sin = Math.sin(ang);
          const x = el.x + ox;
          const y = el.y + oy;
          if (!img) {
            // Unsupported image: a light placeholder box keeps the layout readable.
            out.push(`q 0.9 0.9 0.9 rg ${X(x)} ${Y(y + el.h)} ${num(el.w * K)} ${num(el.h * K)} re f Q`);
            break;
          }
          // Unit square -> image rect: x axis along the top edge, y axis up from the bottom-left corner.
          const blx = x - sin * el.h;
          const bly = y + cos * el.h;
          out.push('q');
          if (el.opacity !== undefined && el.opacity < 1) out.push(`/${res.alpha(el.opacity, el.opacity)} gs`);
          out.push(`${num(el.w * K * cos)} ${num(-el.w * K * sin)} ${num(el.h * K * sin)} ${num(el.h * K * cos)} ${X(blx)} ${Y(bly)} cm /${img.key} Do`);
          out.push('Q');
          break;
        }
        case 'group': {
          const nx = ox + (el.dx ?? 0);
          const ny = oy + (el.dy ?? 0);
          if (el.clip) {
            const c = el.clip;
            out.push('q');
            out.push(`${X(c.x + nx)} ${Y(c.y + ny + c.h)} ${num(c.w * K)} ${num(c.h * K)} re W n`);
            walk(el.children, nx, ny);
            out.push('Q');
          } else walk(el.children, nx, ny);
          break;
        }
      }
    }
  };
  walk(page.elements, 0, 0);
  return out.join('\n');
}

/** Assemble objects into a PDF file with a correct cross-reference table. */
class PdfFile {
  private objects: (Uint8Array[] | null)[] = [];

  reserve(): number {
    this.objects.push(null);
    return this.objects.length;
  }

  set(id: number, ...parts: (string | Uint8Array)[]): void {
    this.objects[id - 1] = parts.map((p) => (typeof p === 'string' ? latin1(p) : p));
  }

  add(...parts: (string | Uint8Array)[]): number {
    const id = this.reserve();
    this.set(id, ...parts);
    return id;
  }

  /** A stream object: dictionary entries (without << >>) plus data. */
  stream(dict: string, data: Uint8Array): number {
    return this.add(`<< ${dict ? `${dict} ` : ''}/Length ${data.length} >>\nstream\n`, data, '\nendstream');
  }

  build(rootId: number, infoId: number): Uint8Array {
    const chunks: Uint8Array[] = [];
    let size = 0;
    const push = (b: Uint8Array): void => {
      chunks.push(b);
      size += b.length;
    };
    push(latin1('%PDF-1.4\n%âãÏÓ\n'));
    const offsets: number[] = [];
    this.objects.forEach((parts, i) => {
      offsets.push(size);
      push(latin1(`${i + 1} 0 obj\n`));
      for (const p of parts ?? [latin1('null')]) push(p);
      push(latin1('\nendobj\n'));
    });
    const xrefAt = size;
    let xref = `xref\n0 ${this.objects.length + 1}\n0000000000 65535 f\r\n`;
    for (const o of offsets) xref += `${String(o).padStart(10, '0')} 00000 n\r\n`;
    xref += `trailer\n<< /Size ${this.objects.length + 1} /Root ${rootId} 0 R /Info ${infoId} 0 R >>\nstartxref\n${xrefAt}\n%%EOF\n`;
    push(latin1(xref));
    const out = new Uint8Array(size);
    let at = 0;
    for (const c of chunks) {
      out.set(c, at);
      at += c.length;
    }
    return out;
  }
}

/** Write pages to a PDF document. */
export async function buildPdf(pages: PdfPage[], opts: PdfOptions = {}): Promise<Uint8Array> {
  const file = new PdfFile();
  const catalogId = file.reserve();
  const pagesId = file.reserve();
  const res = new Resources();
  const contents = pages.map((pg) => pageContent(pg, res));

  const fontIds = FONTS.map((f) => file.add(`<< /Type /Font /Subtype /Type1 /BaseFont /${f.base} /Encoding /WinAnsiEncoding >>`));
  const imageIds = new Map<string, number>();
  for (const img of res.images.values()) {
    if (!img) continue;
    const cs = img.components === 1 ? '/DeviceGray' : img.components === 4 ? '/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]' : '/DeviceRGB';
    imageIds.set(img.key, file.stream(`/Type /XObject /Subtype /Image /Width ${img.w} /Height ${img.h} /ColorSpace ${cs} /BitsPerComponent 8 /Filter /DCTDecode`, img.bytes));
  }
  const gsIds = new Map<string, number>();
  for (const a of res.alphas.values()) gsIds.set(a.key, file.add(`<< /Type /ExtGState /ca ${num(a.fill)} /CA ${num(a.stroke)} >>`));

  const fontDict = FONTS.map((f, i) => `/${f.key} ${fontIds[i]} 0 R`).join(' ');
  const xobjDict = [...imageIds.entries()].map(([k, id]) => `/${k} ${id} 0 R`).join(' ');
  const gsDict = [...gsIds.entries()].map(([k, id]) => `/${k} ${id} 0 R`).join(' ');
  const resources = `<< /ProcSet [/PDF /Text /ImageB /ImageC] /Font << ${fontDict} >>${xobjDict ? ` /XObject << ${xobjDict} >>` : ''}${gsDict ? ` /ExtGState << ${gsDict} >>` : ''} >>`;
  const resId = file.add(resources);

  const pageIds: number[] = [];
  for (let i = 0; i < pages.length; i++) {
    const raw = latin1(contents[i]);
    let data = raw;
    let filter = '';
    if (opts.deflate) {
      try {
        data = await opts.deflate(raw);
        filter = ' /Filter /FlateDecode';
      } catch {
        data = raw;
      }
    }
    const contentId = file.stream(filter.trim(), data);
    const pg = pages[i];
    pageIds.push(file.add(`<< /Type /Page /Parent ${pagesId} 0 R /MediaBox [0 0 ${num(pg.w * K)} ${num(pg.h * K)}] /Resources ${resId} 0 R /Contents ${contentId} 0 R >>`));
  }
  file.set(pagesId, `<< /Type /Pages /Kids [${pageIds.map((id) => `${id} 0 R`).join(' ')}] /Count ${pageIds.length} >>`);
  file.set(catalogId, `<< /Type /Catalog /Pages ${pagesId} 0 R >>`);
  const info = [
    `/Producer ${infoString('Open 3D House Designer')}`,
    `/Creator ${infoString('Open 3D House Designer')}`,
    `/CreationDate (${pdfDate(opts.creationDate ?? new Date())})`,
    opts.title ? `/Title ${infoString(opts.title)}` : '',
    opts.author ? `/Author ${infoString(opts.author)}` : '',
    opts.subject ? `/Subject ${infoString(opts.subject)}` : '',
  ]
    .filter(Boolean)
    .join(' ');
  const infoId = file.add(`<< ${info} >>`);
  return file.build(catalogId, infoId);
}

/** zlib compression with the browser's CompressionStream (undefined where unavailable). */
export function browserDeflate(): ((data: Uint8Array) => Promise<Uint8Array>) | undefined {
  const CS = (globalThis as { CompressionStream?: new (format: string) => TransformStream<Uint8Array, Uint8Array> }).CompressionStream;
  if (!CS) return undefined;
  return async (data: Uint8Array) => {
    const stream = new Blob([data as BlobPart]).stream().pipeThrough(new CS('deflate'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  };
}
