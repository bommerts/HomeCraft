// Mesh file writers that three.js does not provide: COLLADA 1.4.1 (.dae,
// which SketchUp imports natively) and OBJ with an MTL material library.
// Both write geometry, normals, per-material colours and, when texture files
// are given, texture coordinates and image references. COLLADA keeps each
// mesh's transform (`mesh.matrix`) and writes a geometry used by several
// meshes once; OBJ expects world-space meshes.

import * as THREE from 'three';
import type { TextureFile } from './textures';

/** What a writer needs to know about a material. */
export interface MatInfo {
  /** Unique, file-safe name. */
  name: string;
  /** sRGB colour, 0..1. */
  color: [number, number, number];
  /** 1 = opaque. */
  opacity: number;
  /** Colour map file, when textures are written. */
  texture?: TextureFile;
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

/** Name, sRGB colour (texture-tinted when no texture file is written) and opacity of three.js materials, with unique names. */
export class MaterialNamer {
  private infos = new Map<string, MatInfo>();
  private used = new Set<string>();

  constructor(private textures?: Map<THREE.Material, TextureFile>) {}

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
    const texture = this.textures?.get(m);
    if (!texture) {
      const avg = averageTextureColor(std.map);
      if (avg) color = [color[0] * avg[0], color[1] * avg[1], color[2] * avg[2]];
    }
    info = { name, color: color.map((c) => Math.max(0, Math.min(1, c))) as [number, number, number], opacity: m.transparent ? Math.max(0.05, Math.min(1, m.opacity)) : 1 };
    if (texture) info.texture = texture;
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

/** Triangle runs of a mesh: [material, first index, index count] using its groups. */
function runs(mesh: THREE.Mesh): { material: THREE.Material; start: number; count: number }[] {
  const geo = mesh.geometry as THREE.BufferGeometry;
  const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  const total = geo.index ? geo.index.count : (geo.getAttribute('position')?.count ?? 0);
  const groups = geo.groups.length && Array.isArray(mesh.material) ? geo.groups : [{ start: 0, count: total, materialIndex: 0 }];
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

/** Transformed texture coordinate of a vertex. */
function uvOf(uv: THREE.BufferAttribute, v: number, m: THREE.Matrix3, out: THREE.Vector3): THREE.Vector3 {
  return out.set(uv.getX(v), uv.getY(v), 1).applyMatrix3(m);
}

export interface ColladaOptions {
  /** Unit of the coordinates, e.g. { name: 'inch', meter: 0.0254 }. */
  unit?: { name: string; meter: number };
  upAxis?: 'Y_UP' | 'Z_UP';
  /** ISO date for <created>/<modified> (default now). */
  date?: string;
  /** Colour map files by material (paths relative to the .dae). */
  textures?: Map<THREE.Material, TextureFile>;
}

/**
 * COLLADA 1.4.1 document: one node per mesh (with its matrix), geometries
 * written once however many nodes use them, Lambert materials with colours
 * or textures.
 */
export function writeCollada(meshes: THREE.Mesh[], opts: ColladaOptions = {}): string {
  const unit = opts.unit ?? { name: 'inch', meter: 0.0254 };
  const date = opts.date ?? new Date().toISOString();
  const namer = new MaterialNamer(opts.textures);
  const geoms: string[] = [];
  const nodes: string[] = [];
  const usedNames = new Set<string>();
  const written = new Map<string, { id: string; binds: string[] }>();
  const v3 = new THREE.Vector3();
  meshes.forEach((mesh, mi) => {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
    if (!pos || pos.count < 3) return;
    const parts = runs(mesh);
    if (!parts.length) return;
    const name = safeName(mesh.name || `mesh_${mi}`, usedNames);
    const gkey = `${geo.uuid}|${parts.map((r) => r.material.uuid).join(',')}`;
    let g = written.get(gkey);
    if (!g) {
      if (!geo.getAttribute('normal')) geo.computeVertexNormals();
      const nor = geo.getAttribute('normal') as THREE.BufferAttribute;
      const uv = geo.getAttribute('uv') as THREE.BufferAttribute | undefined;
      const id = `geom-${written.size}`;
      const p: string[] = [];
      const n: string[] = [];
      for (let i = 0; i < pos.count; i++) {
        p.push(num(pos.getX(i)), num(pos.getY(i)), num(pos.getZ(i)));
        n.push(num(nor.getX(i)), num(nor.getY(i)), num(nor.getZ(i)));
      }
      const tris: string[] = [];
      const binds: string[] = [];
      const uvSources: string[] = [];
      const seen = new Set<string>();
      const uvByMat = new Map<string, string>();
      for (const r of parts) {
        const info = namer.info(r.material);
        const count = Math.floor(r.count / 3);
        let uvId: string | undefined;
        if (info.texture && uv) {
          uvId = uvByMat.get(info.name);
          if (!uvId) {
            uvId = `${id}-uv${uvByMat.size}`;
            uvByMat.set(info.name, uvId);
            const t: string[] = [];
            for (let i = 0; i < uv.count; i++) {
              uvOf(uv, i, info.texture.matrix, v3);
              t.push(num(v3.x), num(v3.y));
            }
            uvSources.push(
              `<source id="${uvId}"><float_array id="${uvId}-array" count="${t.length}">${t.join(' ')}</float_array><technique_common><accessor source="#${uvId}-array" count="${uv.count}" stride="2"><param name="S" type="float"/><param name="T" type="float"/></accessor></technique_common></source>`,
            );
          }
        }
        const idx: string[] = [];
        for (let k = 0; k < count * 3; k++) {
          const v = indexAt(geo, r.start + k);
          idx.push(uvId ? `${v} ${v} ${v}` : `${v} ${v}`);
        }
        tris.push(
          `<triangles material="${info.name}" count="${count}"><input semantic="VERTEX" source="#${id}-vertices" offset="0"/><input semantic="NORMAL" source="#${id}-normals" offset="1"/>` +
            (uvId ? `<input semantic="TEXCOORD" source="#${uvId}" offset="2" set="0"/>` : '') +
            `<p>${idx.join(' ')}</p></triangles>`,
        );
        if (!seen.has(info.name)) {
          seen.add(info.name);
          binds.push(
            info.texture && uvId
              ? `<instance_material symbol="${info.name}" target="#mat-${info.name}"><bind_vertex_input semantic="UVSET0" input_semantic="TEXCOORD" input_set="0"/></instance_material>`
              : `<instance_material symbol="${info.name}" target="#mat-${info.name}"/>`,
          );
        }
      }
      geoms.push(
        `<geometry id="${id}" name="${xml(name)}"><mesh>` +
          `<source id="${id}-positions"><float_array id="${id}-positions-array" count="${p.length}">${p.join(' ')}</float_array><technique_common><accessor source="#${id}-positions-array" count="${pos.count}" stride="3"><param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/></accessor></technique_common></source>` +
          `<source id="${id}-normals"><float_array id="${id}-normals-array" count="${n.length}">${n.join(' ')}</float_array><technique_common><accessor source="#${id}-normals-array" count="${pos.count}" stride="3"><param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/></accessor></technique_common></source>` +
          uvSources.join('') +
          `<vertices id="${id}-vertices"><input semantic="POSITION" source="#${id}-positions"/></vertices>` +
          tris.join('') +
          `</mesh></geometry>`,
      );
      g = { id, binds };
      written.set(gkey, g);
    }
    mesh.updateMatrix();
    const m = mesh.matrix;
    const matrix = m.equals(new THREE.Matrix4())
      ? ''
      : `<matrix sid="transform">${[0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15].map((i) => num(m.elements[i])).join(' ')}</matrix>`;
    nodes.push(
      `<node id="node-${mi}" name="${xml(name)}" type="NODE">${matrix}<instance_geometry url="#${g.id}" name="${xml(name)}"><bind_material><technique_common>${g.binds.join('')}</technique_common></bind_material></instance_geometry></node>`,
    );
  });
  const mats = namer.all();
  const images: string[] = [];
  const imageIds = new Map<string, string>();
  for (const m of mats) {
    if (!m.texture || imageIds.has(m.texture.path)) continue;
    const id = `img-${imageIds.size}`;
    imageIds.set(m.texture.path, id);
    images.push(`<image id="${id}" name="${id}"><init_from>${xml(m.texture.path)}</init_from></image>`);
  }
  const effects = mats.map((m) => {
    const img = m.texture ? imageIds.get(m.texture.path) : undefined;
    const params = img
      ? `<newparam sid="${img}-surface"><surface type="2D"><init_from>${img}</init_from></surface></newparam><newparam sid="${img}-sampler"><sampler2D><source>${img}-surface</source></sampler2D></newparam>`
      : '';
    const diffuse = img ? `<texture texture="${img}-sampler" texcoord="UVSET0"/>` : `<color sid="diffuse">${m.color.map(num).join(' ')} 1</color>`;
    return (
      `<effect id="mat-${m.name}-effect"><profile_COMMON>${params}<technique sid="common"><lambert><diffuse>${diffuse}</diffuse>` +
      (m.opacity < 1 ? `<transparent opaque="A_ONE"><color>1 1 1 1</color></transparent><transparency><float sid="transparency">${num(m.opacity)}</float></transparency>` : '') +
      `</lambert></technique></profile_COMMON></effect>`
    );
  });
  const materials = mats.map((m) => `<material id="mat-${m.name}" name="${xml(m.name)}"><instance_effect url="#mat-${m.name}-effect"/></material>`);
  return [
    '<?xml version="1.0" encoding="utf-8"?>',
    '<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">',
    `<asset><contributor><authoring_tool>Open 3D House Designer</authoring_tool></contributor><created>${date}</created><modified>${date}</modified><unit name="${xml(unit.name)}" meter="${unit.meter}"/><up_axis>${opts.upAxis ?? 'Y_UP'}</up_axis></asset>`,
    images.length ? `<library_images>${images.join('')}</library_images>` : '',
    `<library_effects>${effects.join('')}</library_effects>`,
    `<library_materials>${materials.join('')}</library_materials>`,
    `<library_geometries>${geoms.join('\n')}</library_geometries>`,
    `<library_visual_scenes><visual_scene id="scene" name="House">${nodes.join('\n')}</visual_scene></library_visual_scenes>`,
    '<scene><instance_visual_scene url="#scene"/></scene>',
    '</COLLADA>',
    '',
  ]
    .filter((l) => l !== '')
    .concat('')
    .join('\n');
}

/**
 * OBJ text (referencing `mtlFile`) and the matching MTL material library.
 * Meshes are written in world space (their own transforms are ignored).
 */
export function writeObj(meshes: THREE.Mesh[], mtlFile: string, textures?: Map<THREE.Material, TextureFile>): { obj: string; mtl: string } {
  const namer = new MaterialNamer(textures);
  const out: string[] = ['# Open 3D House Designer', `mtllib ${mtlFile}`];
  const usedNames = new Set<string>();
  const v3 = new THREE.Vector3();
  let base = 1;
  let vtBase = 1;
  meshes.forEach((mesh, mi) => {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
    if (!pos || pos.count < 3) return;
    if (!geo.getAttribute('normal')) geo.computeVertexNormals();
    const nor = geo.getAttribute('normal') as THREE.BufferAttribute;
    const uv = geo.getAttribute('uv') as THREE.BufferAttribute | undefined;
    const parts = runs(mesh);
    if (!parts.length) return;
    out.push(`o ${safeName(mesh.name || `mesh_${mi}`, usedNames)}`);
    for (let i = 0; i < pos.count; i++) out.push(`v ${num(pos.getX(i))} ${num(pos.getY(i))} ${num(pos.getZ(i))}`);
    for (let i = 0; i < pos.count; i++) out.push(`vn ${num(nor.getX(i))} ${num(nor.getY(i))} ${num(nor.getZ(i))}`);
    for (const r of parts) {
      const info = namer.info(r.material);
      out.push(`usemtl ${info.name}`);
      // Texture coordinates of this run's vertices, transformed for its texture.
      const vt = new Map<number, number>();
      if (info.texture && uv) {
        for (let k = 0; k < r.count; k++) {
          const v = indexAt(geo, r.start + k);
          if (vt.has(v)) continue;
          uvOf(uv, v, info.texture.matrix, v3);
          out.push(`vt ${num(v3.x)} ${num(v3.y)}`);
          vt.set(v, vtBase++);
        }
      }
      for (let k = 0; k + 2 < r.count; k += 3) {
        const f = [0, 1, 2].map((j) => {
          const v = indexAt(geo, r.start + k + j);
          const t = vt.get(v);
          return t !== undefined ? `${v + base}/${t}/${v + base}` : `${v + base}//${v + base}`;
        });
        out.push(`f ${f.join(' ')}`);
      }
    }
    base += pos.count;
  });
  const mtl: string[] = ['# Open 3D House Designer'];
  for (const m of namer.all()) {
    mtl.push('', `newmtl ${m.name}`, 'Ka 0 0 0', `Kd ${m.color.map(num).join(' ')}`, 'Ks 0.04 0.04 0.04', 'Ns 12', `d ${num(m.opacity)}`, `Tr ${num(1 - m.opacity)}`, 'illum 2');
    if (m.texture) mtl.push(`map_Kd ${m.texture.path}`);
  }
  return { obj: out.join('\n') + '\n', mtl: mtl.join('\n') + '\n' };
}
