// Small procedural textures for the fallback cladding materials (lap
// siding, board & batten, shingles, brick, ledgestone) so typed walls read
// correctly on their own. The Materials feature replaces the material
// definitions with its own richer versions.

import { seededRandom } from '../../core/materials';
import { registerTextureGenerator } from '../../core/registry';

function canvas(size = 256): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement('canvas');
  c.width = size;
  c.height = size;
  return [c, c.getContext('2d')!];
}

/** Fine grain speckle so flat boards don't look plastic. */
function grain(g: CanvasRenderingContext2D, size: number, rnd: () => number, amount = 900): void {
  for (let i = 0; i < amount; i++) {
    g.fillStyle = rnd() < 0.5 ? `rgba(0,0,0,${rnd() * 0.05})` : `rgba(255,255,255,${rnd() * 0.06})`;
    g.fillRect(rnd() * size, rnd() * size, 1 + rnd() * 6, 1);
  }
}

// Lap siding: 48" tile, 6" exposure (8 courses); each board shades from the shadow of the one above.
registerTextureGenerator({
  id: 'wall-types-lap',
  generate() {
    const [c, g] = canvas(256);
    const rnd = seededRandom(17);
    const course = c.height / 8;
    for (let i = 0; i < 8; i++) {
      const y = i * course;
      const grad = g.createLinearGradient(0, y, 0, y + course);
      grad.addColorStop(0, '#9c9c9c');
      grad.addColorStop(0.12, '#e6e6e6');
      grad.addColorStop(1, '#ffffff');
      g.fillStyle = grad;
      g.fillRect(0, y, c.width, course);
      g.fillStyle = 'rgba(0,0,0,0.35)';
      g.fillRect(0, y, c.width, 1.5);
    }
    grain(g, c.width, rnd);
    return c;
  },
});

// Board and batten: 48" tile, battens every 16".
registerTextureGenerator({
  id: 'wall-types-batten',
  generate() {
    const [c, g] = canvas(256);
    const rnd = seededRandom(23);
    g.fillStyle = '#f2f2f2';
    g.fillRect(0, 0, c.width, c.height);
    grain(g, c.width, rnd, 600);
    const step = c.width / 3;
    const bw = (2.5 / 48) * c.width;
    for (let i = 0; i < 3; i++) {
      const x = i * step + step / 2 - bw / 2;
      g.fillStyle = 'rgba(0,0,0,0.28)';
      g.fillRect(x + bw, 0, 3, c.height);
      g.fillStyle = 'rgba(0,0,0,0.12)';
      g.fillRect(x - 1, 0, 1, c.height);
      g.fillStyle = '#ffffff';
      g.fillRect(x, 0, bw, c.height);
      g.fillStyle = 'rgba(0,0,0,0.06)';
      g.fillRect(x + bw - 2, 0, 2, c.height);
    }
    return c;
  },
});

// Cedar shingles: 48" tile, 6" courses of random-width shingles with staggered joints.
registerTextureGenerator({
  id: 'wall-types-shingle',
  generate() {
    const [c, g] = canvas(256);
    const rnd = seededRandom(31);
    const course = c.height / 8;
    const px = c.width / 48;
    for (let i = 0; i < 8; i++) {
      const y = i * course;
      let x = -rnd() * 6 * px;
      while (x < c.width) {
        const w = (4 + rnd() * 6) * px;
        const tone = 205 + rnd() * 50;
        g.fillStyle = `rgb(${tone}, ${tone - 8}, ${tone - 18})`;
        const draw = (ox: number): void => g.fillRect(x + ox, y, w, course);
        draw(0);
        if (x + w > c.width) draw(-c.width);
        g.fillStyle = 'rgba(0,0,0,0.3)';
        g.fillRect(x, y, 1.2, course);
        x += w;
      }
      g.fillStyle = 'rgba(0,0,0,0.45)';
      g.fillRect(0, y + course - 2, c.width, 2);
    }
    grain(g, c.width, rnd, 1400);
    return c;
  },
});

// Modular brick in running bond: 32" tile, 8" x 2 2/3" courses with 3/8" joints.
registerTextureGenerator({
  id: 'wall-types-brick',
  generate() {
    const [c, g] = canvas(256);
    const rnd = seededRandom(41);
    const px = c.width / 32;
    g.fillStyle = '#c9c2b6';
    g.fillRect(0, 0, c.width, c.height);
    const courseH = c.height / 12;
    const joint = 0.375 * px;
    for (let r = 0; r < 12; r++) {
      const y = r * courseH;
      const shift = r % 2 ? 4 * px : 0;
      for (let k = -1; k < 4; k++) {
        const x = k * 8 * px + shift;
        const red = 140 + rnd() * 40;
        g.fillStyle = `rgb(${red}, ${55 + rnd() * 25}, ${42 + rnd() * 18})`;
        g.fillRect(x + joint / 2, y + joint / 2, 8 * px - joint, courseH - joint);
        g.fillStyle = 'rgba(0,0,0,0.18)';
        g.fillRect(x + joint / 2, y + courseH - joint / 2 - 1.5, 8 * px - joint, 1.5);
      }
    }
    grain(g, c.width, rnd, 1600);
    return c;
  },
});

// Ledgestone: 48" tile of thin stacked stones in grey-browns.
registerTextureGenerator({
  id: 'wall-types-stone',
  generate() {
    const [c, g] = canvas(256);
    const rnd = seededRandom(53);
    const px = c.width / 48;
    g.fillStyle = '#4b463f';
    g.fillRect(0, 0, c.width, c.height);
    let y = 0;
    while (y < c.height) {
      const h = (1.5 + rnd() * 2.5) * px;
      let x = -rnd() * 10 * px;
      while (x < c.width) {
        const w = (6 + rnd() * 14) * px;
        const t = 120 + rnd() * 70;
        const warm = rnd() * 18;
        g.fillStyle = `rgb(${t + warm}, ${t + warm * 0.4}, ${t - 6})`;
        const gap = 0.8;
        const hh = Math.min(h, c.height - y) - gap;
        g.fillRect(x + gap, y + gap, w - gap * 2, hh - gap);
        if (x + w > c.width) g.fillRect(x - c.width + gap, y + gap, w - gap * 2, hh - gap);
        g.fillStyle = 'rgba(255,255,255,0.12)';
        g.fillRect(x + gap, y + gap, w - gap * 2, 1);
        x += w;
      }
      y += h;
    }
    grain(g, c.width, rnd, 1800);
    return c;
  },
});
