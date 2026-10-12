// Fences: picket, privacy board, split rail, chain link, wrought iron and
// horizontal slat fences drawn as polylines, with posts every 8' (or less),
// optional gates, following the terrain in 3D (Site > Fences).

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerProps, registerTool, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { COLORS, ICONS, editItem, isSiteLevel, polyTool, registerPolyEntity, segmentDimensions } from './common';
import { fenceLayout, type FenceBay, type FenceLayout } from './fence-layout';
import { heightSampler } from './field';
import { pointAt, polylineLength, projectOnPolyline } from './geom';
import { FENCE_STYLES, siteDefaults, siteLevelId, type Fence, type FenceStyle } from './model';
import { TriBuilder } from './tri-builder';
import { warnIfOutside } from './terrain';

const list = (d: { fences?: Fence[] }): Fence[] | undefined => d.fences;

export function layoutOf(f: Fence): FenceLayout {
  return fenceLayout(f.pts, !!f.closed, f.postSpacing, f.gates ?? []);
}

function fencePath(f: Fence): Vec2[] {
  return f.closed && f.pts.length >= 3 ? [...f.pts, f.pts[0]] : f.pts;
}

registerPolyEntity<Fence>({
  type: 'fence',
  prefix: 'fn',
  list,
  ensureList: (d) => (d.fences ??= []),
  title: (_app, f) => `${FENCE_STYLES[f.style]?.label ?? 'Fence'} Fence`,
  closed: (f) => !!f.closed,
  extraHandles(app, f): Handle[] {
    const path = fencePath(f);
    return (f.gates ?? []).map((g, i) => ({
      p: pointAt(path, g.s).p,
      kind: 'move' as const,
      cursor: 'grab',
      drag: () => ({
        move(p: Vec2) {
          const ff = app.store.data.fences?.find((x) => x.id === f.id);
          const gate = ff?.gates?.[i];
          if (!ff || !gate) return;
          const L = polylineLength(ff.pts, !!ff.closed);
          const s = projectOnPolyline(fencePath(ff), p).s;
          gate.s = Math.round(Math.max(gate.width / 2, Math.min(L - gate.width / 2, s)));
        },
      }),
    }));
  },
  overlay: (app, f, d) => segmentDimensions(app, d, f.pts, !!f.closed, 6),
});

// ---------------------------------------------------------------------------
// Plan

const POST_SIZE: Record<FenceStyle, { size: number; round: boolean }> = {
  picket: { size: 3.5, round: false },
  privacy: { size: 3.5, round: false },
  horizontal: { size: 2.5, round: false },
  'split-rail': { size: 7, round: true },
  'chain-link': { size: 2.4, round: true },
  'wrought-iron': { size: 2.5, round: false },
};

function drawFence(d: DrawingBuilder, f: Fence, zoom: number): void {
  const path = fencePath(f);
  const lay = layoutOf(f);
  const pxs = 1 / Math.max(zoom, 0.02);
  const weight = f.style === 'chain-link' || f.style === 'wrought-iron' ? 1 : 1.4;
  // The fence line, broken at gates.
  for (const bay of lay.bays) {
    if (bay.gate) continue;
    const seg = slicePath(path, bay.s0, bay.s1);
    if (f.style === 'split-rail') {
      d.poly(seg, { stroke: { color: COLORS.fence, width: 0.75 } });
      d.poly(seg, { stroke: { color: COLORS.fence, planWidth: 4 } });
      d.poly(seg, { stroke: { color: '#f7f6f2', planWidth: 2 } });
    } else d.poly(seg, { stroke: { color: COLORS.fence, width: weight } });
    if (f.style === 'chain-link') {
      // "x" marks between posts.
      const len = bay.s1 - bay.s0;
      const n = Math.max(1, Math.floor(len / 48));
      const r = Math.max(2, 3.5 * pxs);
      for (let k = 0; k < n; k++) {
        const at = pointAt(path, bay.s0 + (len * (k + 0.5)) / n);
        const u = at.dir;
        const v = { x: -u.y, y: u.x };
        d.line({ x: at.p.x - (u.x + v.x) * r, y: at.p.y - (u.y + v.y) * r }, { x: at.p.x + (u.x + v.x) * r, y: at.p.y + (u.y + v.y) * r }, { color: COLORS.fence, width: 0.75 });
        d.line({ x: at.p.x - (u.x - v.x) * r, y: at.p.y - (u.y - v.y) * r }, { x: at.p.x + (u.x - v.x) * r, y: at.p.y + (u.y - v.y) * r }, { color: COLORS.fence, width: 0.75 });
      }
    }
  }
  // Posts.
  const ps = POST_SIZE[f.style];
  for (const post of lay.posts) {
    const s = Math.max(ps.size * (post.end && f.style === 'chain-link' ? 1.25 : 1), 2.2 * pxs);
    if (ps.round) d.circle(post.p, s / 2, { fill: COLORS.fence });
    else {
      const u = post.dir;
      const v = { x: -u.y, y: u.x };
      const h = s / 2;
      d.polygon(
        [
          { x: post.p.x - u.x * h - v.x * h, y: post.p.y - u.y * h - v.y * h },
          { x: post.p.x + u.x * h - v.x * h, y: post.p.y + u.y * h - v.y * h },
          { x: post.p.x + u.x * h + v.x * h, y: post.p.y + u.y * h + v.y * h },
          { x: post.p.x - u.x * h + v.x * h, y: post.p.y - u.y * h + v.y * h },
        ],
        { fill: COLORS.fence },
      );
    }
  }
  // Gates: the leaf drawn open with its swing.
  for (const bay of lay.bays) {
    if (!bay.gate) continue;
    const w = Math.hypot(bay.b.x - bay.a.x, bay.b.y - bay.a.y);
    if (w < 1) continue;
    const u = { x: (bay.b.x - bay.a.x) / w, y: (bay.b.y - bay.a.y) / w };
    const v = { x: -u.y, y: u.x };
    const hinge = bay.a;
    const open = { x: hinge.x + v.x * w, y: hinge.y + v.y * w };
    d.line(hinge, open, { color: COLORS.fence, width: 1.25 });
    const a0 = Math.atan2(u.y, u.x);
    const a1 = Math.atan2(v.y, v.x);
    d.arc(hinge, w, a0, a1, { stroke: { color: COLORS.fence, width: 0.6, dash: [4, 3] }, ccw: true });
  }
  if (!lay.posts.length) d.poly(path, { stroke: { color: COLORS.fence, width: weight } });
}

function slicePath(path: Vec2[], s0: number, s1: number): Vec2[] {
  const out: Vec2[] = [pointAt(path, s0).p];
  let acc = 0;
  for (let i = 0; i + 1 < path.length; i++) {
    acc += Math.hypot(path[i + 1].x - path[i].x, path[i + 1].y - path[i].y);
    if (acc > s0 + 1e-6 && acc < s1 - 1e-6) out.push(path[i + 1]);
  }
  out.push(pointAt(path, s1).p);
  return out;
}

registerDrawer({
  id: 'fences',
  order: 45,
  draw(app, d, level, opts) {
    if (opts.ghost || !isSiteLevel(app, level.id)) return;
    for (const f of app.store.data.fences ?? []) {
      d.with({ layer: 'site', ref: { type: 'fence', id: f.id }, pick: 2 }, () => drawFence(d, f, opts.zoom));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

const STYLE_MATS: Record<FenceStyle, { posts: string; rails: string; infill: string }> = {
  picket: { posts: 'paint-white', rails: 'paint-white', infill: 'paint-white' },
  privacy: { posts: 'wood-cedar', rails: 'wood-cedar', infill: 'wood-cedar' },
  horizontal: { posts: 'metal-black', rails: 'metal-black', infill: 'wood-cedar' },
  'split-rail': { posts: 'wood-pine', rails: 'wood-pine', infill: 'wood-pine' },
  'chain-link': { posts: 'metal-galvanized', rails: 'metal-galvanized', infill: 'fence-chainlink' },
  'wrought-iron': { posts: 'metal-black', rails: 'metal-black', infill: 'metal-black' },
};

interface FenceParts {
  posts: TriBuilder;
  rails: TriBuilder;
  infill: TriBuilder;
}

/** Bays shortened by half a post at each end (so rails and boards meet the post faces). */
function bayFrame(bay: FenceBay, inset: number): { ax: number; az: number; bx: number; bz: number; ux: number; uz: number; L: number } | null {
  const L0 = Math.hypot(bay.b.x - bay.a.x, bay.b.y - bay.a.y);
  if (L0 < inset * 2 + 0.5) return null;
  const ux = (bay.b.x - bay.a.x) / L0;
  const uz = (bay.b.y - bay.a.y) / L0;
  return { ax: bay.a.x + ux * inset, az: bay.a.y + uz * inset, bx: bay.b.x - ux * inset, bz: bay.b.y - uz * inset, ux, uz, L: L0 - inset * 2 };
}

function buildFenceParts(f: Fence, H: (x: number, y: number) => number): FenceParts {
  const parts: FenceParts = { posts: new TriBuilder(), rails: new TriBuilder(), infill: new TriBuilder() };
  const lay = layoutOf(f);
  const h = f.height;
  const style = f.style;
  const ps = POST_SIZE[style];
  // Posts
  for (const post of lay.posts) {
    const g = H(post.p.x, post.p.y);
    const { x, y: z } = post.p;
    if (style === 'split-rail') parts.posts.cylinder(x, z, g - 6, g + h + 2, 3.5, 8);
    else if (style === 'chain-link') {
      const r = post.end ? 1.4 : 1.1;
      parts.posts.cylinder(x, z, g - 6, g + h + 1, r, 8);
      parts.posts.cylinder(x, z, g + h + 1, g + h + 2.2, r + 0.35, 8);
    } else {
      const top = style === 'wrought-iron' ? g + h + 2 : style === 'horizontal' ? g + h : g + h + 2;
      parts.posts.post(x, z, g - 6, top, ps.size, ps.size, post.dir.x, post.dir.y);
      if (style === 'picket' || style === 'privacy') parts.posts.pyramid(x, z, top, 1.25, ps.size + 0.5, ps.size + 0.5, post.dir.x, post.dir.y);
      if (style === 'wrought-iron') parts.posts.pyramid(x, z, top, 2.5, ps.size * 0.9, ps.size * 0.9, post.dir.x, post.dir.y);
    }
  }
  // Bays
  for (const bay of lay.bays) {
    const fr = bayFrame(bay, ps.size / 2);
    if (!fr) continue;
    const ga = H(bay.a.x, bay.a.y);
    const gb = H(bay.b.x, bay.b.y);
    const base = (t: number): number => ga + (gb - ga) * t;
    const gate = bay.gate;
    const lift = gate ? 2 : 0;
    const pad = gate ? 0.75 : 0;
    const ax = fr.ax + fr.ux * pad;
    const az = fr.az + fr.uz * pad;
    const bx = fr.bx - fr.ux * pad;
    const bz = fr.bz - fr.uz * pad;
    const L = fr.L - pad * 2;
    if (L < 1) continue;
    const rail = (y: number, w: number, hh: number, side = 0, tube = false): void => {
      if (tube) parts.rails.tube(ax, az, ga + y, bx, bz, gb + y, w / 2, 6);
      else parts.rails.beam(ax, az, ga + y, bx, bz, gb + y, w, hh, side);
    };
    const full = fr.L + ps.size;
    const along = (pitch: number, width: number, fn: (x: number, z: number, t: number) => void): void => {
      const n = Math.max(1, Math.floor((L + pitch - width) / pitch));
      const used = (n - 1) * pitch + width;
      const start = (L - used) / 2 + width / 2;
      for (let k = 0; k < n; k++) {
        const s = start + k * pitch;
        // Fraction along the whole bay (post centre to post centre) for the ground line.
        const t = full > 0 ? (ps.size / 2 + pad + s) / full : 0;
        fn(ax + fr.ux * s, az + fr.uz * s, Math.max(0, Math.min(1, t)));
      }
    };
    switch (style) {
      case 'picket': {
        rail(8 + lift, 1.5, 3.5, -1.2);
        rail(h - 12 + lift, 1.5, 3.5, -1.2);
        along(6, 3.5, (x, z, t) => {
          const b = base(t) + 2 + lift;
          const top = base(t) + h;
          parts.infill.post(x, z, b, top - 3, 3.5, 0.75, fr.ux, fr.uz);
          parts.infill.pyramid(x, z, top - 3, 3, 3.5, 0.75, fr.ux, fr.uz);
        });
        if (gate) parts.rails.beam(ax, az, ga + 10 + lift, bx, bz, gb + h - 14 + lift, 1.5, 3.5, -1.2);
        break;
      }
      case 'privacy': {
        rail(6 + lift, 1.5, 3.5, -1.1);
        rail(h / 2 + lift, 1.5, 3.5, -1.1);
        rail(h - 9 + lift, 1.5, 3.5, -1.1);
        along(5.75, 5.5, (x, z, t) => parts.infill.post(x, z, base(t) + 2 + lift, base(t) + h, 5.5, 0.625, fr.ux, fr.uz));
        if (gate) parts.rails.beam(ax, az, ga + 9 + lift, bx, bz, gb + h - 13 + lift, 1.5, 3.5, -1.1);
        break;
      }
      case 'horizontal': {
        const pitch = 6.25;
        for (let y = 3 + lift; y + 5.5 <= h + 0.01; y += pitch) parts.infill.beam(ax, az, ga + y, bx, bz, gb + y, 0.75, 5.5);
        break;
      }
      case 'split-rail': {
        for (const k of [0.18, 0.5, 0.82]) parts.rails.beam(fr.ax - fr.ux * 3, fr.az - fr.uz * 3, ga + h * k - 2.5, fr.bx + fr.ux * 3, fr.bz + fr.uz * 3, gb + h * k - 2.5, 3.5, 5);
        break;
      }
      case 'chain-link': {
        rail(h - 1, 1.6, 1.6, 0, true);
        if (gate) {
          rail(2 + lift, 1.6, 1.6, 0, true);
          parts.rails.cylinder(ax, az, ga + 2, ga + h - 1, 0.8, 6);
          parts.rails.cylinder(bx, bz, gb + 2, gb + h - 1, 0.8, 6);
        }
        parts.infill.panel([ax, ga + 1 + lift, az], [bx, gb + 1 + lift, bz], [bx, gb + h - 1, bz], [ax, ga + h - 1, az]);
        break;
      }
      case 'wrought-iron': {
        rail(4 + lift, 1, 1.5);
        rail(h - 6 + lift, 1, 1.5);
        along(4.5, 0.625, (x, z, t) => {
          const b = base(t) + 4 + lift;
          const top = base(t) + h - 1;
          parts.infill.post(x, z, b, top, 0.625, 0.625, fr.ux, fr.uz);
          parts.infill.pyramid(x, z, top, 2.5, 1.3, 1.3, fr.ux, fr.uz);
        });
        break;
      }
    }
  }
  return parts;
}

registerBuilder3D({
  id: 'site-fences',
  order: 62,
  build(ctx) {
    const fences = ctx.plan.fences;
    if (!fences?.length) return;
    const H = heightSampler(ctx.store);
    const levelId = siteLevelId(ctx.plan);
    for (const f of fences) {
      const parts = buildFenceParts(f, H);
      const ref = { type: 'fence', id: f.id };
      const mats = STYLE_MATS[f.style];
      for (const slot of ['posts', 'rails', 'infill'] as const) {
        const b = parts[slot];
        if (b.empty) continue;
        const surface = `${f.id}:${slot}`;
        const mesh = new THREE.Mesh(b.geometry(), ctx.mat(surface, mats[slot]));
        ctx.add(mesh, { layer: 'site', ref, levelId, surface, shadows: f.style !== 'chain-link' || slot !== 'infill' });
      }
      // Walk-through: a fence blocks except at its gates.
      const lay = layoutOf(f);
      for (const bay of lay.bays) {
        if (bay.gate) continue;
        const ga = H(bay.a.x, bay.a.y);
        const gb = H(bay.b.x, bay.b.y);
        ctx.addBlocker({ a: bay.a, b: bay.b, thickness: 4, y0: Math.min(ga, gb) - 6, y1: Math.max(ga, gb) + f.height });
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Tool

const newFence = { style: null as FenceStyle | null, height: null as number | null };

function toolStyle(app: App): FenceStyle {
  return newFence.style ?? siteDefaults(app.store.data).fenceStyle;
}

/** Height for new fences: the tool's, else Default Settings > Terrain > Fencing (for its style), else the style's. */
function toolHeight(app: App, style: FenceStyle): number {
  if (newFence.height !== null) return newFence.height;
  const s = siteDefaults(app.store.data);
  return s.fenceHeight !== null && s.fenceStyle === style ? s.fenceHeight : FENCE_STYLES[style].height;
}

function fenceFields(app: App): PropSection[] {
  const style = toolStyle(app);
  return [
    {
      title: 'New fences',
      fields: [
        {
          kind: 'select',
          label: 'Style',
          value: style,
          options: (Object.keys(FENCE_STYLES) as FenceStyle[]).map((k) => ({ value: k, label: FENCE_STYLES[k].label })),
          set: (v) => {
            newFence.style = v as FenceStyle;
            newFence.height = null;
            app.ui.refreshPanels();
          },
        },
        {
          kind: 'length',
          label: 'Height',
          value: toolHeight(app, style),
          min: 12,
          max: 144,
          set: (v) => {
            newFence.height = v;
          },
        },
      ],
    },
  ];
}

registerTool(
  polyTool({
    id: 'site-fence',
    label: 'Fence',
    menu: 'Site/Fences',
    order: 40,
    icon: ICONS.fence,
    close: 'optional',
    noun: 'fence',
    preview(app, d, pts) {
      const style = toolStyle(app);
      const f: Fence = { id: 'preview', pts, style, height: 0, postSpacing: siteDefaults(app.store.data).postSpacing };
      d.with({ layer: 'overlay' }, () => drawFence(d, f, app.editor.zoom));
    },
    finish(app, pts, closed) {
      const style = toolStyle(app);
      const fence: Fence = {
        id: newId('fn'),
        pts: pts.map((p) => ({ ...p })),
        closed: closed || undefined,
        style,
        height: toolHeight(app, style),
        postSpacing: siteDefaults(app.store.data).postSpacing,
      };
      app.store.commit((d) => {
        (d.fences ??= []).push(fence);
      });
      warnIfOutside(app, fence.pts, 'fence');
    },
    idleProps: (app) => fenceFields(app),
  }),
);

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'fence',
  type: 'fence',
  order: 0,
  sections(app, ref) {
    const f = app.store.data.fences?.find((x) => x.id === ref.id);
    if (!f) return null;
    const edit = (fn: (x: Fence, d: PlanData) => void): void => editItem(app, list, ref.id, fn);
    const lay = layoutOf(f);
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Style',
        value: f.style,
        options: (Object.keys(FENCE_STYLES) as FenceStyle[]).map((k) => ({ value: k, label: FENCE_STYLES[k].label })),
        set: (v) =>
          edit((x) => {
            const was = FENCE_STYLES[x.style]?.height;
            x.style = v as FenceStyle;
            if (x.height === was) x.height = FENCE_STYLES[x.style].height;
          }),
      },
      { kind: 'length', label: 'Height', value: f.height, min: 12, max: 144, set: (v) => edit((x) => (x.height = v)) },
      { kind: 'length', label: 'Post spacing (max)', value: f.postSpacing, min: 24, max: 192, set: (v) => edit((x) => (x.postSpacing = v)) },
      { kind: 'checkbox', label: 'Closed', value: !!f.closed, set: (v) => edit((x) => (x.closed = v && x.pts.length >= 3 ? true : undefined)) },
      { kind: 'info', label: 'Length', value: formatLength(lay.length) },
      { kind: 'info', label: 'Posts', value: String(lay.posts.length) },
    ];
    const gates: Field[] = [];
    (f.gates ?? []).forEach((g, i) => {
      gates.push({ kind: 'length', label: `Gate ${i + 1} width`, value: g.width, min: 12, max: 240, set: (v) => edit((x) => x.gates && x.gates[i] && (x.gates[i].width = v)) });
      gates.push({ kind: 'button', label: `Remove gate ${i + 1}`, run: () => edit((x) => x.gates?.splice(i, 1)) });
    });
    gates.push({
      kind: 'button',
      label: 'Add gate',
      primary: true,
      run: () =>
        edit((x) => {
          // In the middle of the longest straight run.
          const path = fencePath(x);
          let best = 0;
          let at = 0;
          let acc = 0;
          for (let i = 0; i + 1 < path.length; i++) {
            const L = Math.hypot(path[i + 1].x - path[i].x, path[i + 1].y - path[i].y);
            if (L > best) {
              best = L;
              at = acc + L / 2;
            }
            acc += L;
          }
          (x.gates ??= []).push({ s: Math.round(at), width: Math.min(42, Math.max(12, best - 12)) });
        }),
    });
    return [
      { title: `${FENCE_STYLES[f.style].label} Fence`, order: 0, fields: [...fields, { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() }] },
      { title: 'Gates', order: 1, fields: gates },
    ];
  },
});
