// Feature edges for line-drawing techniques, found across many meshes at
// once (unlike THREE.EdgesGeometry, which works per mesh and per shared
// vertex). The model is built from separate pieces — wall segments meeting
// end to end, wall parts beside, below and above windows — whose end caps
// would otherwise draw seam lines across continuous surfaces.
//
// Every triangle edge is placed on its supporting line; edges on the same
// line are split at each other's end points (so partial overlaps match).
// Along each resulting interval, faces that exactly oppose each other (the
// back-to-back caps of two pieces) cancel out, and a line is drawn only
// where the remaining faces meet at a crease or a surface has an open edge.

/** Matching tolerance for positions (1/32 inch) and directions. */
const Q = 32;
const QD = 2000;

interface LineGroup {
  /** Unit direction and the line's point nearest the origin. */
  d: [number, number, number];
  o: [number, number, number];
  /** Edges on this line: parameter range and the face normal. */
  edges: { t0: number; t1: number; nx: number; ny: number; nz: number }[];
}

/**
 * Line segments (x0 y0 z0 x1 y1 z1 ...) of the feature edges of a triangle
 * soup given as world-space positions (9 numbers per triangle).
 * `thresholdDeg`: faces meeting at a smaller angle are treated as smooth.
 */
export function featureEdges(triangles: ArrayLike<number>, thresholdDeg = 30): number[] {
  const cosT = Math.cos((thresholdDeg * Math.PI) / 180);
  const groups = new Map<string, LineGroup>();
  const n = triangles.length - (triangles.length % 9);
  const addEdge = (ax: number, ay: number, az: number, bx: number, by: number, bz: number, nx: number, ny: number, nz: number): void => {
    let dx = bx - ax;
    let dy = by - ay;
    let dz = bz - az;
    const len = Math.hypot(dx, dy, dz);
    if (len < 1 / Q) return;
    dx /= len;
    dy /= len;
    dz /= len;
    // Canonical direction so both orientations of an edge share a line.
    const e = 1e-6;
    if (dx < -e || (Math.abs(dx) <= e && (dy < -e || (Math.abs(dy) <= e && dz < 0)))) {
      dx = -dx;
      dy = -dy;
      dz = -dz;
    }
    const ta = ax * dx + ay * dy + az * dz;
    const tb = bx * dx + by * dy + bz * dz;
    const ox = ax - ta * dx;
    const oy = ay - ta * dy;
    const oz = az - ta * dz;
    const key = `${Math.round(dx * QD)},${Math.round(dy * QD)},${Math.round(dz * QD)}|${Math.round(ox * Q)},${Math.round(oy * Q)},${Math.round(oz * Q)}`;
    let g = groups.get(key);
    if (!g) groups.set(key, (g = { d: [dx, dy, dz], o: [ox, oy, oz], edges: [] }));
    g.edges.push({ t0: Math.min(ta, tb), t1: Math.max(ta, tb), nx, ny, nz });
  };
  for (let i = 0; i < n; i += 9) {
    const ax = triangles[i];
    const ay = triangles[i + 1];
    const az = triangles[i + 2];
    const bx = triangles[i + 3];
    const by = triangles[i + 4];
    const bz = triangles[i + 5];
    const cx = triangles[i + 6];
    const cy = triangles[i + 7];
    const cz = triangles[i + 8];
    const ux = bx - ax;
    const uy = by - ay;
    const uz = bz - az;
    const vx = cx - ax;
    const vy = cy - ay;
    const vz = cz - az;
    let nx = uy * vz - uz * vy;
    let ny = uz * vx - ux * vz;
    let nz = ux * vy - uy * vx;
    const len = Math.hypot(nx, ny, nz);
    if (len < 1e-9) continue;
    nx /= len;
    ny /= len;
    nz /= len;
    addEdge(ax, ay, az, bx, by, bz, nx, ny, nz);
    addEdge(bx, by, bz, cx, cy, cz, nx, ny, nz);
    addEdge(cx, cy, cz, ax, ay, az, nx, ny, nz);
  }

  const out: number[] = [];
  const tol = 1 / Q;
  const normals: number[] = [];
  for (const g of groups.values()) {
    // Elementary intervals between all end points on this line.
    const ts: number[] = [];
    for (const e of g.edges) ts.push(e.t0, e.t1);
    ts.sort((a, b) => a - b);
    const cuts: number[] = [];
    for (const t of ts) if (!cuts.length || t - cuts[cuts.length - 1] > tol) cuts.push(t);
    if (cuts.length < 2) continue;
    let runStart: number | null = null;
    const flush = (end: number): void => {
      if (runStart === null) return;
      const [dx, dy, dz] = g.d;
      const [ox, oy, oz] = g.o;
      out.push(ox + dx * runStart, oy + dy * runStart, oz + dz * runStart, ox + dx * end, oy + dy * end, oz + dz * end);
      runStart = null;
    };
    for (let k = 0; k + 1 < cuts.length; k++) {
      const lo = cuts[k];
      const hi = cuts[k + 1];
      normals.length = 0;
      for (const e of g.edges) if (e.t0 <= lo + tol && e.t1 >= hi - tol) normals.push(e.nx, e.ny, e.nz);
      const draw = isFeature(normals, cosT);
      if (draw && runStart === null) runStart = lo;
      else if (!draw) flush(lo);
    }
    flush(cuts[cuts.length - 1]);
  }
  return out;
}

/** Do faces with these normals (x, y, z triples) along an edge make a visible line? */
function isFeature(nr: number[], cosT: number): boolean {
  const count = nr.length / 3;
  if (count === 0) return false;
  const alive = new Array<boolean>(count).fill(true);
  // Back-to-back faces (e.g. the end caps of two wall pieces meeting) cancel.
  for (let i = 0; i < count; i++) {
    if (!alive[i]) continue;
    for (let j = i + 1; j < count; j++) {
      if (!alive[j]) continue;
      const d = nr[i * 3] * nr[j * 3] + nr[i * 3 + 1] * nr[j * 3 + 1] + nr[i * 3 + 2] * nr[j * 3 + 2];
      if (d < -0.9995) {
        alive[i] = false;
        alive[j] = false;
        break;
      }
    }
  }
  const live: number[] = [];
  for (let i = 0; i < count; i++) if (alive[i]) live.push(i);
  if (live.length === 1) return true; // an open boundary
  for (let a = 0; a < live.length; a++) {
    for (let b = a + 1; b < live.length; b++) {
      const i = live[a];
      const j = live[b];
      const d = nr[i * 3] * nr[j * 3] + nr[i * 3 + 1] * nr[j * 3 + 1] + nr[i * 3 + 2] * nr[j * 3 + 2];
      if (d < cosT) return true;
    }
  }
  return false;
}
