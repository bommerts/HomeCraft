// Mesh file writers that three.js does not provide: COLLADA 1.4.1 (.dae,
// which SketchUp imports natively) and OBJ with an MTL material library.
// Both take meshes whose geometry is already in world coordinates (identity
// transforms) and write geometry, normals and per-material colours.

import * as THREE from 'three';

/** What a writer needs to know about a material. */
export interface MatInfo {
  /** Unique, file-safe name. */
  name: string;
  /** sRGB colour, 0..1. */
  color: [number, number, number];
  /** 1 = opaque. */
  opacity: number;
}

/** Average colour of a material's texture (browser only), cached per texture. */
const textureColor = new WeakMap<object, [number, number, number] | null>();

function averageTextureColor(tex: THREE.Texture | null | undefined): [number, number, number] | null {
  const img = tex?.image as (CanvasImageSource & { width?: number; height?: number }) | undefined;
  if (!img || typeof document === 'undefined') return null;
  if (textureColor.has(img as object)) return textureColor.get(img as object) ?? null;
  let out: [number, number, number] | null = null;
  try {
    const c = document.createElement('canvas');
    c.width = 8;
    c.height = 8;
    const ctx = c.getContext('2d');
    if (ctx && (img.width ?? 0) > 0) {
      ctx.drawImage(img, 0, 0, 8, 8);
      const d = ctx.getImageData(0, 0, 8, 8).data;
      let r = 0;
      let g = 0;
      let b = 0;
      for (let i = 0; i < d.length; i += 4) {
        r += d[i];
        g += d[i + 1];
        b += d[i + 2];
      }
      const n = d.length / 4;
      out = [r / n / 255, g / n / 255, b / n / 255];
    }
  } catch {
    out = null;
  }
  textureColor.set(img as object, out);
  return out;
}

/** Name, sRGB colour (texture-tinted) and opacity of three.js materials, with unique names. */
export class MaterialNamer {
  private infos = new Map<string, MatInfo>();
  private used = new Set<string>();

  info(m: THREE.Material): MatInfo {
    let info = this.infos.get(m.uuid);
    if (info) return info;
    const base = (m.name || m.type || 'material').replace(/[^A-Za-z0-9_.-]+/g, '_').replace(/^_+|_+$/g, '') || 'material';
    let name = base;
    for (let i = 2; this.used.has(name); i++) name = `${base}_${i}`;
    this.used.add(name);
    const std = m as THREE.MeshStandardMaterial;
    const col = new THREE.Color(1, 1, 1);
    if (std.color) col.copy(std.color);
    const rgb = { r: 1, g: 1, b: 1 };
    col.getRGB(rgb as THREE.RGB, THREE.SRGBColorSpace);
    let color: [number, number, number] = [rgb.r, rgb.g, rgb.b];
    const avg = averageTextureColor(std.map);
    if (avg) color = [color[0] * avg[0], color[1] * avg[1], color[2] * avg[2]];
    info = { name, color: color.map((c) => Math.max(0, Math.min(1, c))) as [number, number, number], opacity: m.transparent ? Math.max(0.05, Math.min(1, m.opacity)) : 1 };
    this.infos.set(m.uuid, info);
    return info;
  }

  all(): MatInfo[] {
    return [...this.infos.values()];
  }
}

const num = (n: number): string => {
  if (!Number.isFinite(n) || Math.abs(n) < 5e-6) return '0';
  return String(Math.round(n * 10000) / 10000);
};

const xml = (s: string): string => s.replace(/[<>&"']/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;', "'": '&apos;' })[c]!);

/** Triangle runs of a mesh: [material, first vertex index, vertex count] using its groups. */
function runs(mesh: THREE.Mesh): { material: THREE.Material; start: number; count: number }[] {
  const geo = mesh.geometry as THREE.BufferGeometry;
  const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  const total = geo.index ? geo.index.count : (geo.getAttribute('position')?.count ?? 0);
  const groups = geo.groups.length ? geo.groups : [{ start: 0, count: total, materialIndex: 0 }];
  const out: { material: THREE.Material; start: number; count: number }[] = [];
  for (const g of groups) {
    const r = { material: mats[g.materialIndex ?? 0] ?? mats[0], start: g.start, count: Math.min(g.count, total - g.start) };
    if (!r.material || r.count < 3) continue;
    // Contiguous groups with the same material become one run.
    const last = out[out.length - 1];
    if (last && last.material === r.material && last.start + last.count === r.start) last.count += r.count;
    else out.push(r);
  }
  return out;
}

function indexAt(geo: THREE.BufferGeometry, i: number): number {
  return geo.index ? geo.index.getX(i) : i;
}

function safeName(s: string, used: Set<string>): string {
  const base = s.replace(/[^A-Za-z0-9_.-]+/g, '_').replace(/^_+|_+$/g, '') || 'mesh';
  let name = base;
  for (let i = 2; used.has(name); i++) name = `${base}_${i}`;
  used.add(name);
  return name;
}

export interface ColladaOptions {
  /** Unit of the coordinates, e.g. { name: 'inch', meter: 0.0254 }. */
  unit?: { name: string; meter: number };
  upAxis?: 'Y_UP' | 'Z_UP';
  /** ISO date for <created>/<modified> (default now). */
  date?: string;
}

/** COLLADA 1.4.1 document with one geometry and node per mesh, coloured Lambert materials. */
export function writeCollada(meshes: THREE.Mesh[], opts: ColladaOptions = {}): string {
  const unit = opts.unit ?? { name: 'inch', meter: 0.0254 };
  const date = opts.date ?? new Date().toISOString();
  const namer = new MaterialNamer();
  const geoms: string[] = [];
  const nodes: string[] = [];
  const usedNames = new Set<string>();
  meshes.forEach((mesh, mi) => {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
    if (!pos || pos.count < 3) return;
    if (!geo.getAttribute('normal')) geo.computeVertexNormals();
    const nor = geo.getAttribute('normal') as THREE.BufferAttribute;
    const parts = runs(mesh);
    if (!parts.length) return;
    const id = `geom-${mi}`;
    const name = safeName(mesh.name || `mesh_${mi}`, usedNames);
    const p: string[] = [];
    const n: string[] = [];
    for (let i = 0; i < pos.count; i++) {
      p.push(num(pos.getX(i)), num(pos.getY(i)), num(pos.getZ(i)));
      n.push(num(nor.getX(i)), num(nor.getY(i)), num(nor.getZ(i)));
    }
    const tris: string[] = [];
    const binds: string[] = [];
    const seen = new Set<string>();
    for (const r of parts) {
      const info = namer.info(r.material);
      const count = Math.floor(r.count / 3);
      const idx: string[] = [];
      for (let k = 0; k < count * 3; k++) {
        const v = indexAt(geo, r.start + k);
        idx.push(`${v} ${v}`);
      }
      tris.push(
        `<triangles material="${info.name}" count="${count}"><input semantic="VERTEX" source="#${id}-vertices" offset="0"/><input semantic="NORMAL" source="#${id}-normals" offset="1"/><p>${idx.join(' ')}</p></triangles>`,
      );
      if (!seen.has(info.name)) {
        seen.add(info.name);
        binds.push(`<instance_material symbol="${info.name}" target="#mat-${info.name}"/>`);
      }
    }
    geoms.push(
      `<geometry id="${id}" name="${xml(name)}"><mesh>` +
        `<source id="${id}-positions"><float_array id="${id}-positions-array" count="${p.length}">${p.join(' ')}</float_array><technique_common><accessor source="#${id}-positions-array" count="${pos.count}" stride="3"><param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/></accessor></technique_common></source>` +
        `<source id="${id}-normals"><float_array id="${id}-normals-array" count="${n.length}">${n.join(' ')}</float_array><technique_common><accessor source="#${id}-normals-array" count="${pos.count}" stride="3"><param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/></accessor></technique_common></source>` +
        `<vertices id="${id}-vertices"><input semantic="POSITION" source="#${id}-positions"/></vertices>` +
        tris.join('') +
        `</mesh></geometry>`,
    );
    nodes.push(
      `<node id="node-${mi}" name="${xml(name)}" type="NODE"><instance_geometry url="#${id}" name="${xml(name)}"><bind_material><technique_common>${binds.join('')}</technique_common></bind_material></instance_geometry></node>`,
    );
  });
  const mats = namer.all();
  const effects = mats.map(
    (m) =>
      `<effect id="mat-${m.name}-effect"><profile_COMMON><technique sid="common"><lambert><diffuse><color sid="diffuse">${m.color.map(num).join(' ')} 1</color></diffuse>` +
      (m.opacity < 1 ? `<transparent opaque="A_ONE"><color>1 1 1 1</color></transparent><transparency><float sid="transparency">${num(m.opacity)}</float></transparency>` : '') +
      `</lambert></technique></profile_COMMON></effect>`,
  );
  const materials = mats.map((m) => `<material id="mat-${m.name}" name="${xml(m.name)}"><instance_effect url="#mat-${m.name}-effect"/></material>`);
  return [
    '<?xml version="1.0" encoding="utf-8"?>',
    '<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">',
    `<asset><contributor><authoring_tool>Open 3D House Designer</authoring_tool></contributor><created>${date}</created><modified>${date}</modified><unit name="${xml(unit.name)}" meter="${unit.meter}"/><up_axis>${opts.upAxis ?? 'Y_UP'}</up_axis></asset>`,
    `<library_effects>${effects.join('')}</library_effects>`,
    `<library_materials>${materials.join('')}</library_materials>`,
    `<library_geometries>${geoms.join('\n')}</library_geometries>`,
    `<library_visual_scenes><visual_scene id="scene" name="House">${nodes.join('\n')}</visual_scene></library_visual_scenes>`,
    '<scene><instance_visual_scene url="#scene"/></scene>',
    '</COLLADA>',
    '',
  ].join('\n');
}

/** OBJ text (referencing `mtlFile`) and the matching MTL material library. */
export function writeObj(meshes: THREE.Mesh[], mtlFile: string): { obj: string; mtl: string } {
  const namer = new MaterialNamer();
  const out: string[] = ['# Open 3D House Designer', `mtllib ${mtlFile}`];
  const usedNames = new Set<string>();
  let base = 1;
  meshes.forEach((mesh, mi) => {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
    if (!pos || pos.count < 3) return;
    if (!geo.getAttribute('normal')) geo.computeVertexNormals();
    const nor = geo.getAttribute('normal') as THREE.BufferAttribute;
    const parts = runs(mesh);
    if (!parts.length) return;
    out.push(`o ${safeName(mesh.name || `mesh_${mi}`, usedNames)}`);
    for (let i = 0; i < pos.count; i++) out.push(`v ${num(pos.getX(i))} ${num(pos.getY(i))} ${num(pos.getZ(i))}`);
    for (let i = 0; i < pos.count; i++) out.push(`vn ${num(nor.getX(i))} ${num(nor.getY(i))} ${num(nor.getZ(i))}`);
    for (const r of parts) {
      out.push(`usemtl ${namer.info(r.material).name}`);
      for (let k = 0; k + 2 < r.count; k += 3) {
        const a = indexAt(geo, r.start + k) + base;
        const b = indexAt(geo, r.start + k + 1) + base;
        const c = indexAt(geo, r.start + k + 2) + base;
        out.push(`f ${a}//${a} ${b}//${b} ${c}//${c}`);
      }
    }
    base += pos.count;
  });
  const mtl: string[] = ['# Open 3D House Designer'];
  for (const m of namer.all()) {
    mtl.push(
      '',
      `newmtl ${m.name}`,
      'Ka 0 0 0',
      `Kd ${m.color.map(num).join(' ')}`,
      'Ks 0.04 0.04 0.04',
      'Ns 12',
      `d ${num(m.opacity)}`,
      `Tr ${num(1 - m.opacity)}`,
      'illum 2',
    );
  }
  return { obj: out.join('\n') + '\n', mtl: mtl.join('\n') + '\n' };
}
