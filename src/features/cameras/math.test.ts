import { describe, expect, it } from 'vitest';
import {
  bearingToHeading,
  bumpsWall,
  cameraAngleOf,
  catmullRom,
  directionOfAngle,
  chooseLookSide,
  directionToEquirect,
  facingWalls,
  equirectToDirection,
  fitOrthoHeight,
  headingPitch,
  headingToBearing,
  keptByPlanes,
  lineIntervals,
  mergeIntervals,
  nextLetterLabel,
  nextNumberedName,
  panoramaSize,
  planeDistance,
  pointAtDistance,
  samplePath,
  sectionDirection,
  sectionPlane,
  sectionPlanes,
  targetFrom,
  uniqueName,
  yawOfDirection,
} from './math';

const close = (a: number, b: number, eps = 1e-6): void => expect(Math.abs(a - b)).toBeLessThan(eps);

describe('equirectangular mapping', () => {
  it('puts the view direction in the middle, right to the right and up at the top', () => {
    const c = equirectToDirection(0.5, 0.5);
    close(c.x, 0);
    close(c.y, 0);
    close(c.z, -1);
    const right = equirectToDirection(0.75, 0.5);
    close(right.x, 1);
    close(right.z, 0);
    const back = equirectToDirection(0, 0.5);
    close(back.z, 1);
    const up = equirectToDirection(0.3, 0);
    close(up.y, 1);
    const down = equirectToDirection(0.9, 1);
    close(down.y, -1);
  });

  it('rotates with the heading', () => {
    // Heading 90° (facing +X): the centre of the image looks along +X.
    const c = equirectToDirection(0.5, 0.5, Math.PI / 2);
    close(c.x, 1);
    close(c.z, 0);
    expect(yawOfDirection({ x: 1, y: 0, z: 0 })).toBeCloseTo(Math.PI / 2);
    expect(yawOfDirection({ x: 0, y: 0, z: -1 })).toBeCloseTo(0);
  });

  it('round-trips directions and image coordinates', () => {
    for (const yaw of [0, 0.7, -2.1, Math.PI]) {
      for (let i = 0; i < 50; i++) {
        const u = (i * 0.137) % 1;
        const v = 0.02 + ((i * 0.311) % 0.96);
        const d = equirectToDirection(u, v, yaw);
        close(Math.hypot(d.x, d.y, d.z), 1);
        const back = directionToEquirect(d, yaw);
        // u wraps at the seam.
        const du = Math.abs(back.u - u);
        expect(Math.min(du, 1 - du)).toBeLessThan(1e-9);
        close(back.v, v, 1e-9);
      }
    }
  });

  it('sizes panoramas 2:1 with whole cube faces', () => {
    expect(panoramaSize(4096)).toEqual({ width: 4096, height: 2048, face: 1024 });
    expect(panoramaSize(8192)).toEqual({ width: 8192, height: 4096, face: 2048 });
  });
});

describe('walkthrough path splines', () => {
  it('passes through every control point', () => {
    const pts = [
      { x: 0, y: 0 },
      { x: 120, y: 0 },
      { x: 120, y: 120 },
      { x: 240, y: 200 },
    ];
    const curve = catmullRom(pts, { step: 4 });
    for (const p of pts) expect(curve.some((q) => Math.hypot(q.x - p.x, q.y - p.y) < 1e-9)).toBe(true);
    expect(curve[0]).toEqual(pts[0]);
    expect(curve[curve.length - 1]).toEqual(pts[3]);
  });

  it('measures a straight path exactly and samples by distance', () => {
    const path = samplePath([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
    ]);
    close(path.length, 100);
    const mid = pointAtDistance(path, 25);
    close(mid.p.x, 25);
    close(mid.p.y, 0);
    close(mid.tangent.x, 1);
    // Clamped at the ends.
    expect(pointAtDistance(path, 500).p.x).toBeCloseTo(100);
    expect(pointAtDistance(path, -5).p.x).toBeCloseTo(0);
  });

  it('stays smooth and does not overshoot a sharp corner', () => {
    const path = samplePath([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 100 },
    ]);
    // Longer than the chord, shorter than the legs plus a generous allowance.
    expect(path.length).toBeGreaterThan(Math.hypot(100, 100));
    expect(path.length).toBeLessThan(210);
    for (const p of path.pts) {
      expect(p.x).toBeLessThanOrEqual(100 + 8);
      expect(p.y).toBeGreaterThanOrEqual(-8);
    }
    // Samples are evenly spread by distance.
    const a = pointAtDistance(path, path.length * 0.25).p;
    const b = pointAtDistance(path, path.length * 0.5).p;
    expect(Math.hypot(b.x - a.x, b.y - a.y)).toBeGreaterThan(path.length * 0.2);
  });

  it('wraps around a closed loop', () => {
    const square = [
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 100 },
      { x: 0, y: 100 },
    ];
    const path = samplePath(square, { closed: true });
    const first = path.pts[0];
    const last = path.pts[path.pts.length - 1];
    close(first.x, last.x);
    close(first.y, last.y);
    const p = pointAtDistance(path, path.length + 10).p;
    const q = pointAtDistance(path, 10).p;
    close(p.x, q.x, 1e-6);
    close(p.y, q.y, 1e-6);
  });
});

describe('section planes from a dragged line', () => {
  const a = { x: 0, y: 100 };
  const b = { x: 200, y: 100 };

  it('looks toward the building and cuts away the viewer side', () => {
    // House centre above the line (smaller y = up the screen).
    const look = chooseLookSide(a, b, { x: 100, y: 0 });
    const dir = sectionDirection(a, b, look);
    close(dir.x, 0);
    close(dir.y, -1);
    const plane = sectionPlane(a, b, look);
    // World Z = plan y. A point beyond the line (y = 50) is kept; one in front (y = 150) is cut.
    expect(planeDistance(plane, { x: 30, y: 40, z: 50 })).toBeGreaterThan(0);
    expect(planeDistance(plane, { x: 30, y: 40, z: 150 })).toBeLessThan(0);
    close(planeDistance(plane, { x: 77, y: 5, z: 100 }), 0);
    // The other way round when the house is below the line.
    expect(chooseLookSide(a, b, { x: 100, y: 300 })).toBe(-chooseLookSide(a, b, { x: 100, y: 0 }));
  });

  it('adds back, side and height clips', () => {
    const look = chooseLookSide(a, b, { x: 100, y: 0 });
    const planes = sectionPlanes({ a, b, look, backClip: 60, clipSides: true, clipY: [0, 96] });
    expect(planes).toHaveLength(6);
    expect(keptByPlanes(planes, { x: 100, y: 50, z: 70 })).toBe(true);
    expect(keptByPlanes(planes, { x: 100, y: 50, z: 20 })).toBe(false); // beyond the back clip
    expect(keptByPlanes(planes, { x: -10, y: 50, z: 70 })).toBe(false); // past the line's start
    expect(keptByPlanes(planes, { x: 210, y: 50, z: 70 })).toBe(false); // past the line's end
    expect(keptByPlanes(planes, { x: 100, y: 120, z: 70 })).toBe(false); // above
    expect(keptByPlanes(planes, { x: 100, y: -1, z: 70 })).toBe(false); // below
  });

  it('finds where a cut line crosses a footprint', () => {
    const square = [
      { x: 50, y: 0 },
      { x: 150, y: 0 },
      { x: 150, y: 200 },
      { x: 50, y: 200 },
    ];
    const iv = lineIntervals(a, b, square);
    expect(iv).toHaveLength(1);
    close(iv[0][0], 50);
    close(iv[0][1], 150);
    expect(mergeIntervals([[0, 10], [5, 20], [30, 40]])).toEqual([
      [0, 20],
      [30, 40],
    ]);
  });
});

describe('camera helpers', () => {
  it('converts between position/target and heading/pitch', () => {
    const p = { x: 10, y: 60, z: 20 };
    const t = targetFrom(p, Math.PI / 2, 0.2, 100);
    const hp = headingPitch(p, t);
    close(hp.heading, Math.PI / 2);
    close(hp.pitch, 0.2);
    close(hp.distance, 100);
    expect(headingToBearing(-Math.PI / 2)).toBe(0); // up the screen
    expect(headingToBearing(0)).toBe(90); // to the right
    close(bearingToHeading(180), Math.PI / 2);
  });

  it('fits an orthographic view to a box', () => {
    const h = fitOrthoHeight({ x: 0, y: 0, z: 0 }, { x: 400, y: 200, z: 300 }, { x: 0, y: 0, z: -1 }, { x: 0, y: 1, z: 0 }, 1, 1);
    close(h, 400); // the width (400) needs a 400-high square view
    const h2 = fitOrthoHeight({ x: 0, y: 0, z: 0 }, { x: 400, y: 200, z: 300 }, { x: 0, y: 0, z: -1 }, { x: 0, y: 1, z: 0 }, 4, 1);
    close(h2, 200);
  });

  it('labels and names views uniquely', () => {
    expect(nextLetterLabel([])).toBe('A');
    expect(nextLetterLabel(['A', 'B'])).toBe('C');
    const many = Array.from({ length: 26 }, (_, i) => String.fromCharCode(65 + i));
    expect(nextLetterLabel(many)).toBe('AA');
    expect(nextNumberedName('Camera', ['Camera 1', 'Camera 3'])).toBe('Camera 2');
    expect(uniqueName('Kitchen', ['kitchen'])).toBe('Kitchen (2)');
  });
});

describe('Camera Angle and Camera Bumps Off Walls', () => {
  it('measures Camera Angle counterclockwise from the plan X axis (up the screen is 90°)', () => {
    expect(cameraAngleOf({ x: 1, y: 0 })).toBe(0);
    expect(cameraAngleOf({ x: 0, y: -1 })).toBe(90);
    expect(cameraAngleOf({ x: -1, y: 0 })).toBe(180);
    expect(cameraAngleOf({ x: 0, y: 1 })).toBe(270);
    for (const a of [0, 30, 135, 250, 359]) {
      const d = directionOfAngle(a);
      close(cameraAngleOf(d), a, 1e-3);
      close(Math.hypot(d.x, d.y), 1);
    }
  });

  // A 6" wall along x from (0, 0) to (240, 0).
  const a = { x: 0, y: 0 };
  const b = { x: 240, y: 0 };

  it('stops a camera passing through a wall', () => {
    expect(bumpsWall({ x: 100, y: -40 }, { x: 100, y: 40 }, a, b, 6, 6)).toBe(true);
    expect(bumpsWall({ x: 100, y: -40 }, { x: 100, y: -20 }, a, b, 6, 6)).toBe(false);
  });

  it('keeps it clear of the wall face but lets it back away', () => {
    // 5" from the centre line of a 6" wall: inside the 3" + 6" clearance.
    expect(bumpsWall({ x: 100, y: -20 }, { x: 100, y: -5 }, a, b, 6, 6)).toBe(true);
    expect(bumpsWall({ x: 100, y: -5 }, { x: 100, y: -8 }, a, b, 6, 6)).toBe(false);
    // Past the end of the wall it is free.
    expect(bumpsWall({ x: 260, y: -40 }, { x: 260, y: 40 }, a, b, 6, 6)).toBe(false);
  });
});

describe('Hide Camera-Facing Exterior Walls', () => {
  // A 10' square room; walls drawn clockwise and counterclockwise alike.
  const walls = [
    { id: 'top', a: { x: 0, y: 0 }, b: { x: 120, y: 0 }, thickness: 6 },
    { id: 'right', a: { x: 120, y: 0 }, b: { x: 120, y: 120 }, thickness: 6 },
    { id: 'bottom', a: { x: 0, y: 120 }, b: { x: 120, y: 120 }, thickness: 6 },
    { id: 'left', a: { x: 0, y: 120 }, b: { x: 0, y: 0 }, thickness: 6 },
  ];
  const inside = (p: { x: number; y: number }): boolean => p.x > 0 && p.x < 120 && p.y > 0 && p.y < 120;

  it('hides the walls whose outside faces the camera', () => {
    expect(facingWalls(walls, inside, { x: 60, y: -300 })).toEqual(['top']);
    expect(facingWalls(walls, inside, { x: -300, y: -300 }).sort()).toEqual(['left', 'top']);
    expect(facingWalls(walls, inside, { x: 500, y: 400 }).sort()).toEqual(['bottom', 'right']);
  });

  it('hides nothing seen from inside', () => {
    expect(facingWalls(walls, inside, { x: 60, y: 60 })).toEqual([]);
  });
});
