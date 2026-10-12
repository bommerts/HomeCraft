// Sheet elements -> SVG markup, for the layout editor's preview and for
// printing. User units are points (72 per paper inch), so text sizes stay in
// a normal range. Pure (string building, no DOM).

import type { Rgba } from './color';
import type { El, Seg, StrokeStyle } from './elements';

export const FONT_FAMILY = 'Helvetica, Arial, sans-serif';
const K = 72;

/** Number to compact SVG text (≤ 2 decimals in points). */
export function fmt(v: number): string {
  const r = Math.round(v * 100) / 100;
  return Object.is(r, -0) ? '0' : String(r);
}

const p = (v: number): string => fmt(v * K);

export function escapeXml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}

function rgb(c: Rgba): string {
  return `rgb(${Math.round(c.r)},${Math.round(c.g)},${Math.round(c.b)})`;
}

function pathData(segs: Seg[]): string {
  let d = '';
  for (const s of segs) {
    if (s.k === 'Z') d += 'Z';
    else if (s.k === 'C') d += `C${p(s.x1)} ${p(s.y1)} ${p(s.x2)} ${p(s.y2)} ${p(s.x)} ${p(s.y)}`;
    else d += `${s.k}${p(s.x)} ${p(s.y)}`;
  }
  return d;
}

function strokeAttrs(st: StrokeStyle): string {
  let a = ` stroke="${rgb(st.color)}" stroke-width="${fmt(Math.max(st.width * K, 0.05))}"`;
  if (st.color.a < 1) a += ` stroke-opacity="${fmt(st.color.a)}"`;
  if (st.dash?.length) a += ` stroke-dasharray="${st.dash.map((d) => fmt(d * K)).join(' ')}"`;
  a += ` stroke-linecap="${st.cap ?? 'butt'}" stroke-linejoin="${st.join ?? 'round'}"`;
  return a;
}

export interface SvgOptions {
  /** Prefix for clip-path ids (unique per document/fragment). */
  idPrefix?: string;
}

/** SVG markup for a list of elements (no <svg> wrapper). */
export function svgFragment(els: El[], opts: SvgOptions = {}): string {
  const prefix = opts.idPrefix ?? 'c';
  let clipN = 0;
  const parts: string[] = [];
  const walk = (list: El[]): void => {
    for (const el of list) {
      switch (el.t) {
        case 'path': {
          if (!el.segs.length || (!el.fill && !el.stroke)) break;
          let a = `<path d="${pathData(el.segs)}"`;
          if (el.fill) {
            a += ` fill="${rgb(el.fill)}"`;
            if (el.fill.a < 1) a += ` fill-opacity="${fmt(el.fill.a)}"`;
            if (el.evenOdd) a += ' fill-rule="evenodd"';
          } else a += ' fill="none"';
          if (el.stroke) a += strokeAttrs(el.stroke);
          parts.push(`${a}/>`);
          break;
        }
        case 'text': {
          const anchor = el.align === 'center' ? 'middle' : el.align === 'right' ? 'end' : 'start';
          let a = `<text x="${p(el.x)}" y="${p(el.y)}" font-size="${fmt(el.size * K)}"`;
          if (el.bold) a += ' font-weight="bold"';
          if (el.italic) a += ' font-style="italic"';
          if (anchor !== 'start') a += ` text-anchor="${anchor}"`;
          a += ` fill="${rgb(el.color)}"`;
          if (el.color.a < 1) a += ` fill-opacity="${fmt(el.color.a)}"`;
          if (el.angle) a += ` transform="rotate(${fmt((el.angle * 180) / Math.PI)} ${p(el.x)} ${p(el.y)})"`;
          parts.push(`${a}>${escapeXml(el.text)}</text>`);
          break;
        }
        case 'image': {
          let a = `<image href="${escapeXml(el.src)}" x="${p(el.x)}" y="${p(el.y)}" width="${p(el.w)}" height="${p(el.h)}" preserveAspectRatio="none"`;
          if (el.opacity !== undefined && el.opacity < 1) a += ` opacity="${fmt(el.opacity)}"`;
          if (el.angle) a += ` transform="rotate(${fmt((el.angle * 180) / Math.PI)} ${p(el.x)} ${p(el.y)})"`;
          parts.push(`${a}/>`);
          break;
        }
        case 'group': {
          const t = el.dx || el.dy ? ` transform="translate(${p(el.dx ?? 0)} ${p(el.dy ?? 0)})"` : '';
          parts.push(`<g${t}>`);
          if (el.clip) {
            const id = `${prefix}${clipN++}`;
            const c = el.clip;
            parts.push(`<clipPath id="${id}"><rect x="${p(c.x)}" y="${p(c.y)}" width="${p(c.w)}" height="${p(c.h)}"/></clipPath><g clip-path="url(#${id})">`);
            walk(el.children);
            parts.push('</g>');
          } else walk(el.children);
          parts.push('</g>');
          break;
        }
      }
    }
  };
  walk(els);
  return parts.join('');
}

/** Opening tag of a sheet's <svg> (paper size in inches, user units in points). */
export function svgOpenTag(w: number, h: number, attrs = ''): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${fmt(w)}in" height="${fmt(h)}in" viewBox="0 0 ${p(w)} ${p(h)}" font-family="${FONT_FAMILY}"${attrs ? ` ${attrs}` : ''}>`;
}

/** A complete standalone SVG document for a sheet. */
export function svgDocument(w: number, h: number, els: El[], opts: SvgOptions = {}): string {
  return `${svgOpenTag(w, h)}<rect width="${p(w)}" height="${p(h)}" fill="#ffffff"/>${svgFragment(els, opts)}</svg>`;
}
