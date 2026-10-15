// The materials and colours library: every canonical id from
// docs/MATERIAL-IDS.md (plus many more paint colours, tiles, wallpapers...)
// with PBR parameters and procedural textures sized in real inches.
//
// Textured materials carry their colours in the texture and set
// `tint: '#ffffff'`; `color` is then the representative swatch colour.
// Pure data: safe to import in node tests.

import type { MaterialDef } from '../../core/registry';

type Opt = Partial<Omit<MaterialDef, 'id' | 'name' | 'category' | 'color'>>;
type Params = Record<string, unknown>;

const LIB: MaterialDef[] = [];
let category = '';

function group(name: string): void {
  category = name;
}

/** A plain (untextured) material. */
function solid(id: string, name: string, color: string, roughness: number, o: Opt = {}): void {
  LIB.push({ id, name, category, color, roughness, metalness: 0, ...o });
}

/**
 * A textured material: `gen` with `params`, one tile covering `tile` inches.
 * The swatch colour is `o.color` or the generator's main colour.
 */
function tex(id: string, name: string, gen: string, params: Params, tile: [number, number], roughness: number, o: Opt & { color?: string } = {}): void {
  const { color, ...rest } = o;
  LIB.push({
    id,
    name,
    category,
    color: color ?? String(params.color ?? '#9a9a9a'),
    roughness,
    metalness: 0,
    texture: gen,
    textureParams: params,
    tile,
    tint: '#ffffff',
    ...rest,
  });
}

// ---------------------------------------------------------------------------
group('Paint/Interior');
solid('paint-white', 'Warm White', '#efe9de', 0.92);
solid('paint-ceiling', 'Ceiling White', '#fbfbf8', 1, { emissive: '#4a4945', emissiveIntensity: 0.35 });
solid('paint-cream', 'Cream', '#ede3cc', 0.92);
solid('paint-greige', 'Greige', '#cfc6b8', 0.92);
solid('paint-gray', 'Gray', '#b8b8b4', 0.92);
solid('paint-charcoal', 'Charcoal', '#4a4b4d', 0.9);
solid('paint-black', 'Black', '#222224', 0.88);
solid('paint-navy', 'Navy', '#2b3a55', 0.9);
solid('paint-blue', 'Blue', '#7f9bb3', 0.92);
solid('paint-sage', 'Sage', '#a7b29a', 0.92);
solid('paint-green', 'Green', '#5f7a5c', 0.92);
solid('paint-red', 'Red', '#9b3530', 0.9);
solid('paint-yellow', 'Yellow', '#e8cf86', 0.92);
solid('paint-terracotta', 'Terracotta', '#c06f4f', 0.92);
solid('paint-alabaster', 'Alabaster', '#f0ebe0', 0.92);
solid('paint-linen', 'Linen', '#e9e1d3', 0.92);
solid('paint-ivory', 'Ivory', '#f3ecd9', 0.92);
solid('paint-beige', 'Beige', '#ddd0b9', 0.92);
solid('paint-taupe', 'Taupe', '#a99a88', 0.92);
solid('paint-mushroom', 'Mushroom', '#b9ab98', 0.92);
solid('paint-light-gray', 'Light Gray', '#d6d6d2', 0.92);
solid('paint-silver', 'Silver Gray', '#c4c7c8', 0.92);
solid('paint-slate', 'Slate', '#6d7780', 0.92);
solid('paint-blue-gray', 'Blue Gray', '#8e9ca6', 0.92);
solid('paint-sky', 'Sky Blue', '#bcd3e0', 0.92);
solid('paint-powder-blue', 'Powder Blue', '#c9d8e4', 0.92);
solid('paint-teal', 'Teal', '#3f7b7d', 0.9);
solid('paint-aqua', 'Aqua', '#9fcfc8', 0.92);
solid('paint-mint', 'Mint', '#c8e0cf', 0.92);
solid('paint-olive', 'Olive', '#7f7f55', 0.92);
solid('paint-forest', 'Forest Green', '#34513d', 0.9);
solid('paint-blush', 'Blush', '#e8c9c0', 0.92);
solid('paint-rose', 'Dusty Rose', '#c98d8f', 0.92);
solid('paint-burgundy', 'Burgundy', '#6c2a33', 0.9);
solid('paint-coral', 'Coral', '#e48a72', 0.92);
solid('paint-peach', 'Peach', '#f0c8a8', 0.92);
solid('paint-butter', 'Butter Yellow', '#f3e2a6', 0.92);
solid('paint-mustard', 'Mustard', '#c9a03a', 0.92);
solid('paint-lavender', 'Lavender', '#c7bfd8', 0.92);
solid('paint-plum', 'Plum', '#5c4256', 0.9);
solid('paint-chocolate', 'Chocolate', '#5a4234', 0.9);

group('Paint/Exterior');
solid('paint-ext-white', 'Exterior White', '#f2f0ea', 0.75);
solid('paint-ext-cream', 'Exterior Cream', '#eadfc4', 0.75);
solid('paint-ext-khaki', 'Khaki', '#bfae8c', 0.75);
solid('paint-ext-gray', 'Exterior Gray', '#9a9c9a', 0.75);
solid('paint-ext-charcoal', 'Exterior Charcoal', '#3d3f42', 0.72);
solid('paint-ext-black', 'Exterior Black', '#1f2022', 0.7);
solid('paint-ext-navy', 'Exterior Navy', '#283750', 0.72);
solid('paint-ext-slate-blue', 'Slate Blue', '#5e7389', 0.75);
solid('paint-ext-sage', 'Exterior Sage', '#8f9c80', 0.75);
solid('paint-ext-forest', 'Hunter Green', '#2f4a37', 0.72);
solid('paint-ext-barn-red', 'Barn Red', '#7c2b23', 0.72);
solid('paint-ext-brick-red', 'Brick Red', '#8f3e2e', 0.72);
solid('paint-ext-yellow', 'Colonial Yellow', '#e3c77a', 0.75);
solid('paint-ext-brown', 'Exterior Brown', '#5d4636', 0.72);

group('Trim & Millwork');
solid('trim-white', 'Trim White (Semi-Gloss)', '#fbfaf6', 0.5);
tex('trim-wood', 'Stained Wood Trim', 'wood-grain', { color: '#a5784b', color2: '#6e4a2c', rings: 30, seed: 4 }, [36, 36], 0.55, { bump: 0.1 });
solid('trim-cream', 'Trim Cream', '#f1e9d6', 0.5);
solid('trim-gray', 'Trim Gray', '#8c8f91', 0.5);
solid('trim-black', 'Trim Black', '#252526', 0.45);

group('Doors & Windows');
tex('door-wood', 'Stained Wood Door', 'wood-grain', { color: '#9b7650', color2: '#644427', rings: 26, seed: 8 }, [48, 48], 0.6, { bump: 0.1 });
solid('door-white', 'White Door', '#f6f5f1', 0.45);
solid('door-black', 'Black Door', '#232325', 0.45);
solid('door-red', 'Red Door', '#8e2a26', 0.45);
solid('door-navy', 'Navy Door', '#26344a', 0.45);
tex('door-oak', 'Light Oak Door', 'wood-grain', { color: '#c9a173', color2: '#9a7148', rings: 30, cathedral: 0.25, seed: 12 }, [48, 48], 0.6, { bump: 0.1 });
solid('window-frame-white', 'Window Frame White', '#f4f4f2', 0.5);
solid('window-frame-black', 'Window Frame Black', '#262729', 0.45);
solid('window-frame-bronze', 'Window Frame Bronze', '#4a3b2f', 0.45, { metalness: 0.3 });
solid('window-frame-tan', 'Window Frame Sandstone', '#cdbfa5', 0.5);
tex('window-frame-wood', 'Window Frame Pine', 'wood-grain', { color: '#d4ad7c', color2: '#a87b4b', rings: 24, seed: 14 }, [36, 36], 0.55);

group('Glass & Mirror');
solid('glass-clear', 'Clear Glass', '#bfe3f5', 0.05, { metalness: 0.1, opacity: 0.28, doubleSided: true });
solid('glass-frosted', 'Frosted Glass', '#e6eef1', 0.5, { opacity: 0.62, doubleSided: true });
solid('glass-tinted', 'Tinted Glass', '#5f7279', 0.05, { metalness: 0.15, opacity: 0.5, doubleSided: true });
solid('mirror', 'Mirror', '#dfe6ea', 0.03, { metalness: 0.85 });

// ---------------------------------------------------------------------------
group('Flooring/Wood');
const planks = (color: string, color2: string, rows: number, extra: Params = {}): Params => ({ color, color2, rows, ...extra });
tex('floor-oak', 'Red Oak Plank', 'wood-planks', planks('#c49a6c', '#8a613d', 16, { seed: 7 }), [96, 96], 0.6, { bump: 0.25 });
tex('floor-maple', 'Maple Strip', 'wood-planks', planks('#dcb98c', '#b48a5c', 24, { variation: 0.08, seed: 9 }), [78, 78], 0.55, { bump: 0.2 });
tex('floor-walnut', 'Walnut Plank', 'wood-planks', planks('#6e4a32', '#3f2a1c', 16, { variation: 0.15, seed: 11 }), [80, 80], 0.55, { bump: 0.25 });
tex('floor-hickory', 'Hickory Plank', 'wood-planks', planks('#c89a6a', '#7a5232', 16, { variation: 0.3, seed: 13 }), [80, 80], 0.6, { bump: 0.25 });
tex('floor-gray-wash', 'Gray Wash Wide Plank', 'wood-planks', planks('#b9b1a5', '#857b6f', 12, { variation: 0.1, seed: 15 }), [84, 84], 0.7, { bump: 0.25 });
tex('floor-herringbone', 'Oak Herringbone', 'herringbone', { color: '#c09564', color2: '#86603c', rows: 8, ratio: 4, seed: 17 }, [33.94, 33.94], 0.6, { bump: 0.25 });
tex('floor-white-oak', 'White Oak Wide Plank', 'wood-planks', planks('#d2b48c', '#9c7a52', 12, { variation: 0.1, seed: 19 }), [96, 96], 0.6, { bump: 0.25 });
tex('floor-cherry', 'Cherry Plank', 'wood-planks', planks('#a8603c', '#6c3a22', 20, { seed: 21 }), [80, 80], 0.55, { bump: 0.2 });
tex('floor-ebony', 'Ebony Stained Oak', 'wood-planks', planks('#3a2c24', '#211812', 16, { variation: 0.08, seed: 23 }), [80, 80], 0.5, { bump: 0.2 });
tex('floor-pine', 'Knotty Pine Plank', 'wood-planks', planks('#d9b07a', '#9c6d40', 12, { variation: 0.2, seed: 25 }), [96, 96], 0.65, { bump: 0.25 });
tex('floor-reclaimed', 'Reclaimed Barn Wood', 'wood-planks', planks('#8c6a4c', '#5a412d', 12, { variation: 0.32, jointWidth: 2.2, seed: 27 }), [84, 84], 0.8, { bump: 0.35 });
tex('floor-chevron', 'Oak Chevron', 'herringbone', { color: '#c8a070', color2: '#8c6640', chevron: true, rows: 12, cols: 2, seed: 29 }, [48, 48], 0.6, { bump: 0.25 });

group('Flooring/Tile');
tex('tile-white-12', 'White Porcelain 12"', 'tile-grid', { color: '#efede7', joint: '#cfcac0', cols: 4, rows: 4, surface: 'plain', jointWidth: 3, seed: 31 }, [48, 48], 0.3, { bump: 0.3 });
tex('tile-gray-24', 'Gray Porcelain 24"', 'tile-grid', { color: '#9a9894', joint: '#8a8781', cols: 2, rows: 2, surface: 'concrete', jointWidth: 2, seed: 33 }, [48, 48], 0.45, { bump: 0.3 });
tex('tile-beige-18', 'Beige Stone Tile 18"', 'tile-grid', { color: '#d8c9ad', joint: '#bfb29a', cols: 3, rows: 3, surface: 'stone', jointWidth: 3, variation: 0.06, seed: 35 }, [54, 54], 0.5, { bump: 0.3 });
tex('tile-hex-white', 'White Hexagon 2"', 'hex-tile', { color: '#f3f2ee', joint: '#cbc7be', pairs: 4, seed: 37 }, [12, 12.12], 0.3, { bump: 0.3 });
tex('tile-slate', 'Slate Tile 12"', 'tile-grid', { color: '#5d6265', joint: '#55524d', cols: 3, rows: 3, surface: 'slate', jointWidth: 3, seed: 39 }, [36, 36], 0.75, { bump: 0.5 });
tex('tile-terracotta', 'Terracotta Saltillo 12"', 'tile-grid', { color: '#b8673f', joint: '#b9ab92', cols: 4, rows: 4, surface: 'terracotta', jointWidth: 5, variation: 0.1, seed: 41 }, [48, 48], 0.8, { bump: 0.4 });
tex('tile-marble', 'Marble Tile 18"', 'tile-grid', { color: '#eeece7', vein: '#8d8c88', joint: '#e2dfd8', cols: 2, rows: 2, surface: 'marble', jointWidth: 1.5, seed: 43 }, [36, 36], 0.2, { bump: 0.15 });
tex('tile-checker', 'Black & White Checker 12"', 'checker', { color: '#f1efe9', color2: '#262626', cols: 2, rows: 2, seed: 45 }, [24, 24], 0.3, { color: '#8c8b88', bump: 0.2 });
tex('tile-travertine', 'Travertine 16"', 'tile-grid', { color: '#d9c7a7', joint: '#d0c3a8', cols: 2, rows: 2, surface: 'travertine', jointWidth: 2, variation: 0.06, seed: 47 }, [32, 32], 0.55, { bump: 0.35 });
tex('tile-wood-look', 'Wood-Look Porcelain Plank', 'tile-grid', { color: '#a88462', vein: '#6b4f36', joint: '#7d6a58', cols: 1, rows: 8, offset: 0.5, surface: 'wood', jointWidth: 2, variation: 0.1, rings: 30, seed: 49 }, [36, 48], 0.5, { bump: 0.25 });
tex('tile-hex-black', 'Black Hexagon 2"', 'hex-tile', { color: '#2a2a2b', joint: '#7c7a75', pairs: 4, seed: 51 }, [12, 12.12], 0.3, { bump: 0.3 });
tex('tile-terrazzo', 'Terrazzo Tile 24"', 'terrazzo', { color: '#e8e4dc', seed: 53 }, [24, 24], 0.2, { bump: 0.02 });

group('Wall Tile');
tex('tile-subway-white', 'White Subway 3x6', 'subway', { color: '#f4f3ef', joint: '#d7d3cb', seed: 55 }, [24, 24], 0.2, { bump: 0.35 });
tex('tile-subway-gray', 'Gray Subway 3x6', 'subway', { color: '#b9bcbd', joint: '#a9aaa8', seed: 57 }, [24, 24], 0.2, { bump: 0.35 });
tex('tile-subway-black', 'Black Subway 3x6', 'subway', { color: '#2b2b2c', joint: '#5e5c58', seed: 59 }, [24, 24], 0.18, { bump: 0.35 });
tex('tile-zellige-white', 'White Zellige 4"', 'tile-grid', { color: '#ece8dc', joint: '#d6d0c2', cols: 6, rows: 6, surface: 'zellige', jointWidth: 2.5, variation: 0.06, glaze: true, bevel: 3, seed: 61 }, [24, 24], 0.15, { bump: 0.45 });
tex('tile-zellige-green', 'Green Zellige 4"', 'tile-grid', { color: '#5f8a77', joint: '#c9c4b8', cols: 6, rows: 6, surface: 'zellige', jointWidth: 2.5, variation: 0.1, glaze: true, bevel: 3, seed: 63 }, [24, 24], 0.15, { bump: 0.45 });
tex('tile-penny-white', 'White Penny Round', 'penny-tile', { color: '#f3f2ee', joint: '#bfbab0', pairs: 8, seed: 65 }, [12, 12.12], 0.25, { bump: 0.4 });
tex('tile-mosaic-marble', 'Marble Mosaic 2"', 'tile-grid', { color: '#ebe9e4', vein: '#8d8c88', joint: '#dcd8d0', cols: 12, rows: 12, surface: 'marble', jointWidth: 2, variation: 0.05, seed: 67 }, [24, 24], 0.25, { bump: 0.3 });

group('Flooring/Carpet');
tex('carpet-beige', 'Beige Carpet', 'carpet', { color: '#bfb19a', seed: 71 }, [24, 24], 1, { bump: 0.3 });
tex('carpet-gray', 'Gray Carpet', 'carpet', { color: '#8f8e8a', seed: 73 }, [24, 24], 1, { bump: 0.3 });
tex('carpet-blue', 'Blue Carpet', 'carpet', { color: '#4c5f7d', seed: 75 }, [24, 24], 1, { bump: 0.3 });
tex('carpet-berber', 'Berber Carpet', 'carpet', { color: '#cbbfa8', pattern: 'berber', seed: 77 }, [24, 24], 1, { bump: 0.4 });
tex('carpet-charcoal', 'Charcoal Carpet', 'carpet', { color: '#4a4a4c', seed: 79 }, [24, 24], 1, { bump: 0.3 });

group('Flooring/Resilient');
tex('vinyl-plank-gray', 'Gray Vinyl Plank', 'wood-planks', planks('#a7a29a', '#7b766d', 13, { variation: 0.07, jointWidth: 1, seed: 81 }), [91, 91], 0.55, { bump: 0.15 });
tex('laminate-oak', 'Oak Laminate', 'wood-planks', planks('#c49e70', '#8f6a44', 12, { variation: 0.06, jointWidth: 1, seed: 83 }), [96, 96], 0.45, { bump: 0.15 });
tex('vinyl-plank-oak', 'Natural Oak Vinyl Plank', 'wood-planks', planks('#b88f62', '#87633f', 13, { variation: 0.07, jointWidth: 1, seed: 85 }), [91, 91], 0.55, { bump: 0.15 });

// ---------------------------------------------------------------------------
group('Stone');
tex('stone-granite-black', 'Black Granite', 'granite', { color: '#1d1d1e', palette: ['#3b3b3c', '#0f0f10', '#555350'], flecks: 0.3, seed: 91 }, [24, 24], 0.2);
tex('stone-granite-white', 'White Granite', 'granite', { color: '#e6e3dd', palette: ['#2a2a2a', '#8b877f', '#c0bbb1', '#a7a39b'], flecks: 0.35, seed: 93 }, [24, 24], 0.25);
tex('stone-marble-white', 'White Marble', 'marble', { color: '#eeede9', color2: '#8f8e8a', seed: 95 }, [60, 60], 0.2);
tex('stone-travertine', 'Travertine', 'tile-grid', { color: '#d8c6a5', joint: '#cdbf9f', cols: 2, rows: 2, surface: 'travertine', jointWidth: 1, variation: 0.05, seed: 97 }, [32, 32], 0.5, { bump: 0.35 });
tex('stone-fieldstone', 'Fieldstone', 'fieldstone', { color: '#a59a88', joint: '#c6beb0', seed: 99 }, [60, 60], 0.9, { bump: 0.8 });
tex('stone-ledgestone', 'Ledgestone', 'ledgestone', { color: '#9d9384', joint: '#2a2622', seed: 101 }, [48, 48], 0.9, { bump: 1 });
tex('stone-slate', 'Slate', 'tile-grid', { color: '#5d6265', cols: 1, rows: 1, surface: 'slate', jointWidth: 0, bevel: 0, palette: ['#5d6265', '#565b5e'], seed: 103 }, [36, 36], 0.7, { bump: 0.5 });
tex('stone-limestone', 'Limestone Block', 'ashlar', { color: '#d8ccb4', color2: '#c4b69b', joint: '#ddd5c4', courses: 5, rough: 0.6, pillow: 0.3, seed: 105 }, [72, 72], 0.85, { bump: 0.5 });
tex('stone-sandstone', 'Sandstone Ashlar', 'ashlar', { color: '#c9a77c', color2: '#b08c63', joint: '#d4c1a3', courses: 6, seed: 107 }, [72, 72], 0.9, { bump: 0.6 });
tex('stone-river-rock', 'River Rock', 'fieldstone', { color: '#8d8a83', palette: ['#9a958c', '#7c7a74', '#a9a196', '#6e6c68', '#b3ab9e'], cells: 10, pillow: 1, jointWidth: 7, joint: '#b8b2a6', seed: 109 }, [36, 36], 0.75, { bump: 0.9 });
tex('stone-stacked-slate', 'Stacked Slate', 'ledgestone', { color: '#5a5e61', palette: ['#5a5e61', '#4b4f52', '#6a6c6b', '#55524d', '#636a6e'], joint: '#1e1f20', courses: 26, seed: 111 }, [48, 48], 0.85, { bump: 1 });

group('Countertops');
tex('counter-quartz-white', 'White Quartz', 'speckle', { color: '#f1f0ec', palette: ['#d9d6d0', '#bab6ae', '#fbfbfa'], density: 0.2, seed: 121 }, [24, 24], 0.15);
tex('counter-quartz-gray', 'Gray Quartz', 'speckle', { color: '#9e9d9a', palette: ['#7b7a77', '#c3c2bf', '#5f5e5b'], density: 0.3, seed: 123 }, [24, 24], 0.15);
tex('counter-granite-black', 'Absolute Black Granite', 'granite', { color: '#1b1b1c', palette: ['#2e2e2f', '#101011', '#3f3f40'], flecks: 0.12, seed: 125 }, [24, 24], 0.12);
tex('counter-granite-brown', 'Brown Granite', 'granite', { color: '#4a3a30', palette: ['#1a1513', '#8a6a55', '#2e2420', '#b38c6d'], flecks: 0.55, big: 0.25, seed: 127 }, [24, 24], 0.15);
tex('counter-marble', 'Calacatta Marble', 'marble', { color: '#f2f0ec', color2: '#9c9a95', color3: '#b49a6a', veins: 1, warp: 2.6, sharp: 6, seed: 129 }, [60, 60], 0.15);
tex('counter-butcher-block', 'Butcher Block', 'wood-planks', planks('#c99a64', '#8c6238', 24, { boards: 2.5, variation: 0.22, jointWidth: 0.6, bevel: 0.3, rings: 50, seed: 131 }), [36, 36], 0.55, { bump: 0.1 });
tex('counter-laminate', 'Laminate (Sand)', 'speckle', { color: '#d9d2c4', palette: ['#b6ad9b', '#8e8676', '#efe9de'], density: 0.35, cells: 220, seed: 133 }, [24, 24], 0.4);
tex('counter-concrete', 'Concrete Countertop', 'concrete', { color: '#a9a59c', stain: 0.14, pits: 0.8, seed: 135 }, [48, 48], 0.45, { bump: 0.15 });
tex('counter-soapstone', 'Soapstone', 'marble', { color: '#4a4f50', color2: '#9aa09e', veins: 1, sharp: 14, secondary: 0.3, seed: 137 }, [48, 48], 0.5);
tex('counter-quartz-calacatta', 'Calacatta Quartz', 'marble', { color: '#f6f5f2', color2: '#aaa8a2', veins: 1, warp: 1.8, sharp: 10, secondary: 0.2, cloud: 0.02, seed: 139 }, [60, 60], 0.12);
solid('counter-solid-white', 'Solid Surface White', '#f4f3ef', 0.25);
tex('counter-stainless', 'Stainless Steel Counter', 'brushed', { color: '#c4c6c6', streak: 0.06, seed: 141 }, [12, 12], 0.3, { metalness: 0.6 });

group('Cabinets');
solid('cabinet-white', 'White Painted', '#f2f1ec', 0.45);
solid('cabinet-gray', 'Gray Painted', '#8d9194', 0.45);
solid('cabinet-navy', 'Navy Painted', '#2c3a52', 0.45);
solid('cabinet-green', 'Green Painted', '#55695a', 0.45);
tex('cabinet-maple', 'Natural Maple', 'wood-grain', { color: '#d8b27c', color2: '#b08250', rings: 30, seed: 151 }, [30, 30], 0.5, { bump: 0.08 });
tex('cabinet-cherry', 'Cherry', 'wood-grain', { color: '#9c5a36', color2: '#6b3420', rings: 34, cathedral: 0.4, seed: 153 }, [30, 30], 0.45, { bump: 0.08 });
tex('cabinet-walnut', 'Walnut', 'wood-grain', { color: '#6c4a33', color2: '#3d281b', rings: 30, cathedral: 0.5, seed: 155 }, [30, 30], 0.5, { bump: 0.08 });
tex('cabinet-espresso', 'Espresso', 'wood-grain', { color: '#3a2a21', color2: '#24180f', rings: 30, seed: 157 }, [30, 30], 0.45, { bump: 0.08 });
solid('cabinet-black', 'Black Painted', '#262628', 0.45);
solid('cabinet-cream', 'Cream Painted', '#ece4d0', 0.45);
solid('cabinet-sage', 'Sage Painted', '#a3ae94', 0.45);
solid('cabinet-blue-gray', 'Blue Gray Painted', '#6f8392', 0.45);
tex('cabinet-oak', 'Golden Oak', 'wood-grain', { color: '#c2965f', color2: '#8a6034', rings: 26, cathedral: 0.7, seed: 159 }, [30, 30], 0.45, { bump: 0.08 });

// ---------------------------------------------------------------------------
group('Siding');
const lap = (color: string, extra: Params = {}): Params => ({ color, boards: 8, ...extra });
tex('siding-lap-white', 'Lap Siding White', 'lap-siding', lap('#eeece6', { seed: 161 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-gray', 'Lap Siding Gray', 'lap-siding', lap('#8f9493', { seed: 163 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-blue', 'Lap Siding Blue', 'lap-siding', lap('#6f8aa3', { seed: 165 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-sage', 'Lap Siding Sage', 'lap-siding', lap('#9aa58a', { seed: 167 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-tan', 'Lap Siding Tan', 'lap-siding', lap('#c8b493', { seed: 169 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-red', 'Lap Siding Barn Red', 'lap-siding', lap('#8f3a2c', { seed: 171 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-yellow', 'Lap Siding Yellow', 'lap-siding', lap('#e3c983', { seed: 173 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-lap-charcoal', 'Lap Siding Charcoal', 'lap-siding', lap('#3f4245', { seed: 175 }), [48, 48], 0.7, { bump: 0.6 });
tex('siding-vinyl-white', 'Vinyl Dutch Lap White', 'lap-siding', lap('#f1f0ea', { boards: 12, profile: 'dutch', grain: 0.4, seed: 177 }), [54, 54], 0.5, { bump: 0.5 });
tex('siding-vinyl-gray', 'Vinyl Dutch Lap Gray', 'lap-siding', lap('#a5a8a6', { boards: 12, profile: 'dutch', grain: 0.4, seed: 179 }), [54, 54], 0.5, { bump: 0.5 });
tex('siding-shake-cedar', 'Cedar Shake Siding', 'cedar-shake', { color: '#a57650', color2: '#76502f', rows: 8, seed: 181 }, [48, 56], 0.9, { bump: 0.8 });
tex('siding-shake-gray', 'Weathered Shake Siding', 'cedar-shake', { color: '#a08a72', color2: '#6f6152', rows: 8, weathered: 0.75, seed: 183 }, [48, 56], 0.9, { bump: 0.8, color: '#8e877c' });
tex('siding-board-batten-white', 'Board & Batten White', 'board-batten', { color: '#f0eee8', battens: 3, seed: 185 }, [48, 48], 0.7, { bump: 0.6 });
tex('siding-board-batten-black', 'Board & Batten Black', 'board-batten', { color: '#2b2c2e', battens: 3, seed: 187 }, [48, 48], 0.65, { bump: 0.6 });
tex('siding-fiber-cement-gray', 'Fiber Cement Lap Gray', 'lap-siding', lap('#7e8382', { boards: 7, grain: 0.9, seed: 189 }), [49, 49], 0.75, { bump: 0.6 });
tex('stucco-white', 'Stucco White', 'stucco', { color: '#ece7dc', seed: 191 }, [36, 36], 0.95, { bump: 0.6 });
tex('stucco-tan', 'Stucco Tan', 'stucco', { color: '#d2bc98', seed: 193 }, [36, 36], 0.95, { bump: 0.6 });
tex('stucco-gray', 'Stucco Gray', 'stucco', { color: '#b4b2ab', seed: 195 }, [36, 36], 0.95, { bump: 0.6 });
tex('log-pine', 'Pine Logs', 'log', { color: '#c08b55', color2: '#86592f', joint: '#d8d0c0', rows: 6, seed: 197 }, [72, 48], 0.85, { bump: 0.9 });

group('Masonry');
const brick = (color: string, color2: string, joint: string, extra: Params = {}): Params => ({ color, color2, joint, ...extra });
tex('brick-red', 'Red Brick', 'brick', brick('#9a4a37', '#7d3a2b', '#bdb5a6', { seed: 201 }), [32, 32], 0.92, { bump: 0.6 });
tex('brick-brown', 'Brown Brick', 'brick', brick('#6d4a36', '#523626', '#a59c8d', { seed: 203 }), [32, 32], 0.92, { bump: 0.6 });
tex('brick-white', 'White Brick', 'brick', brick('#e6e1d6', '#cfc6b6', '#ddd7cb', { variation: 0.06, flash: 0.1, seed: 205 }), [32, 32], 0.9, { bump: 0.6 });
tex('brick-painted-white', 'Painted Brick White', 'brick', brick('#f0eee8', '#f0eee8', '#e2dfd8', { painted: true, seed: 207 }), [32, 32], 0.85, { bump: 0.6 });
tex('block-concrete', 'Concrete Block (CMU)', 'brick', brick('#a9a69f', '#9c9991', '#94918a', { courses: 6, cols: 3, surface: 'cmu', jointWidth: 4, variation: 0.05, flash: 0, seed: 209 }), [48, 48], 0.95, { bump: 0.5 });
tex('brick-buff', 'Buff Brick', 'brick', brick('#c9ae86', '#b39670', '#d6ccb9', { seed: 211 }), [32, 32], 0.92, { bump: 0.6 });
tex('brick-black', 'Black Brick', 'brick', brick('#2f2c2b', '#3d3836', '#6f6b66', { variation: 0.08, seed: 213 }), [32, 32], 0.85, { bump: 0.6 });
tex('brick-tumbled', 'Tumbled Brick', 'brick', brick('#8a5a44', '#b07a5e', '#c8bca8', { variation: 0.2, flash: 0.4, seed: 215 }), [32, 32], 0.95, { bump: 0.7 });
tex('brick-painted-gray', 'Painted Brick Gray', 'brick', brick('#8e9091', '#8e9091', '#7f8182', { painted: true, seed: 217 }), [32, 32], 0.85, { bump: 0.6 });

group('Roofing');
const shingle = (color: string, palette: string[], extra: Params = {}): Params => ({ color, palette, rows: 8, ...extra });
tex('roof-shingle-charcoal', 'Charcoal Shingles', 'shingles', shingle('#46484c', ['#5b5d61', '#34353a', '#6a655c'], { seed: 221 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-weathered', 'Weathered Wood Shingles', 'shingles', shingle('#7b7568', ['#8c8577', '#5d584f', '#9a9282'], { seed: 223 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-brown', 'Brown Shingles', 'shingles', shingle('#5b4636', ['#6e5644', '#3e3027', '#7d6a56'], { seed: 225 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-black', 'Black Shingles', 'shingles', shingle('#2a2b2d', ['#38393c', '#1c1d1f', '#45464a'], { seed: 227 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-gray', 'Slate Gray Shingles', 'shingles', shingle('#6e7173', ['#7d8083', '#55585a', '#8a8c8c'], { seed: 229 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-green', 'Hunter Green Shingles', 'shingles', shingle('#4a5848', ['#566454', '#3a4639', '#5f6a55'], { seed: 231 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-shingle-red', 'Red Shingles', 'shingles', shingle('#7a3a2e', ['#8a4536', '#5e2c23', '#94503c'], { seed: 233 }), [36, 40], 0.95, { bump: 0.7 });
tex('roof-3tab-gray', 'Gray 3-Tab Shingles', 'shingles', shingle('#5d5f62', ['#6a6c6f', '#4f5154', '#727374'], { style: '3tab', seed: 235 }), [36, 40], 0.95, { bump: 0.6 });
const seam = (color: string): Params => ({ color, panels: 3, seed: 237 });
tex('roof-metal-black', 'Black Metal Roof', 'standing-seam', seam('#2b2c2e'), [48, 48], 0.45, { metalness: 0.35, bump: 0.5 });
tex('roof-metal-red', 'Red Metal Roof', 'standing-seam', seam('#8a2c24'), [48, 48], 0.45, { metalness: 0.3, bump: 0.5 });
tex('roof-metal-galvalume', 'Galvalume Metal Roof', 'standing-seam', seam('#a7abad'), [48, 48], 0.35, { metalness: 0.6, bump: 0.5 });
tex('roof-metal-green', 'Green Metal Roof', 'standing-seam', seam('#2f4d3a'), [48, 48], 0.45, { metalness: 0.3, bump: 0.5 });
tex('roof-metal-bronze', 'Bronze Metal Roof', 'standing-seam', seam('#4a3a2c'), [48, 48], 0.45, { metalness: 0.35, bump: 0.5 });
tex('roof-metal-white', 'White Metal Roof', 'standing-seam', seam('#e8e8e4'), [48, 48], 0.45, { metalness: 0.2, bump: 0.5 });
tex('roof-tile-clay', 'Clay Barrel Tile', 'barrel-tile', { color: '#b45f3c', color2: '#c88050', seed: 239 }, [48, 48], 0.8, { bump: 0.8 });
tex('roof-slate', 'Slate Roof', 'slate', { color: '#55595e', rows: 8, cols: 4, seed: 241 }, [48, 48], 0.7, { bump: 0.6 });
tex('roof-shake-cedar', 'Cedar Shake Roof', 'cedar-shake', { color: '#9a6e4a', color2: '#6a482d', rows: 6, weathered: 0.2, seed: 243 }, [48, 60], 0.9, { bump: 0.8 });
solid('roof-membrane-white', 'White Roof Membrane (TPO)', '#eeeeea', 0.6);
solid('roof-membrane-black', 'Black Rubber Membrane (EPDM)', '#2c2d2f', 0.85);
tex('roof-gravel', 'Built-Up Roof with Gravel', 'gravel', { color: '#a49d90', palette: ['#b3ab9d', '#8e877b', '#c4bcae', '#7b766d'], cells: 120, seed: 245 }, [24, 24], 0.95, { bump: 0.7 });

// ---------------------------------------------------------------------------
group('Concrete & Paving');
tex('concrete', 'Concrete', 'concrete', { color: '#b9b5ad', seed: 251 }, [60, 60], 0.92, { bump: 0.3 });
tex('concrete-broom', 'Broom-Finish Concrete', 'broom', { color: '#bdb8ae', seed: 253 }, [60, 60], 0.95, { bump: 0.35 });
tex('concrete-stamped', 'Stamped Concrete (Ashlar Slate)', 'ashlar', { color: '#a9927a', color2: '#8e7a64', joint: '#7a6a5a', jointWidth: 4, courses: 5, rough: 0.5, pillow: 0.3, seed: 255 }, [72, 72], 0.7, { bump: 0.4 });
tex('concrete-polished', 'Polished Concrete', 'concrete', { color: '#a8a49d', stain: 0.12, pits: 0.3, seed: 257 }, [96, 96], 0.3, { bump: 0.05 });
tex('concrete-stained', 'Acid-Stained Concrete', 'concrete', { color: '#8d6e57', stain: 0.22, pits: 0.4, seed: 259 }, [96, 96], 0.45, { bump: 0.1 });
tex('asphalt', 'Asphalt', 'asphalt', { color: '#3c3c3d', seed: 261 }, [48, 48], 0.95, { bump: 0.35 });
tex('pavers-brick', 'Brick Pavers (Herringbone)', 'pavers', { color: '#9b5843', palette: ['#9b5843', '#8a4a37', '#a8664c', '#7c4334'], joint: '#c9bb9c', pattern: 'herringbone', seed: 263 }, [45.25, 45.25], 0.85, { bump: 0.5 });
tex('pavers-gray', 'Concrete Pavers (Random)', 'pavers', { color: '#9e9b94', palette: ['#a4a19a', '#8f8c86', '#b2afa7', '#97928a'], joint: '#bdb4a2', pattern: 'random', rows: 6, jointWidth: 3, surface: 'concrete', seed: 265 }, [72, 72], 0.85, { bump: 0.5 });
tex('pavers-tan', 'Tan Pavers (Running Bond)', 'pavers', { color: '#c4a983', palette: ['#c4a983', '#b39773', '#d1b994', '#a98f6b'], joint: '#d2c6aa', pattern: 'running', rows: 8, cols: 4, surface: 'concrete', seed: 267 }, [32, 32], 0.85, { bump: 0.5 });
tex('pavers-charcoal', 'Charcoal Pavers (Basket Weave)', 'pavers', { color: '#4e4d4b', palette: ['#4e4d4b', '#5a5956', '#444341'], joint: '#8f8a80', pattern: 'basket', cols: 4, surface: 'concrete', seed: 269 }, [32, 32], 0.85, { bump: 0.5 });
tex('flagstone', 'Flagstone', 'fieldstone', { color: '#9a8c78', palette: ['#a69378', '#8b7d6b', '#b49e80', '#7f7a70', '#9c8a74'], joint: '#8f8778', cells: 4, jointWidth: 7, pillow: 0.3, seed: 271 }, [96, 96], 0.85, { bump: 0.6 });
tex('cobblestone', 'Cobblestone', 'fieldstone', { color: '#7d7a74', palette: ['#86827b', '#6f6c67', '#918b82', '#5f5d59'], joint: '#4d4a45', cells: 9, stretch: 1, jointWidth: 6, pillow: 1, seed: 273 }, [48, 48], 0.85, { bump: 0.9 });

group('Ground');
tex('gravel', 'Gravel', 'gravel', { color: '#9d978c', seed: 281 }, [30, 30], 0.95, { bump: 0.8 });
tex('gravel-pea', 'Pea Gravel', 'gravel', { color: '#b3a58f', palette: ['#c2b39b', '#a39278', '#d6cab5', '#8f8374', '#b9a07f'], cells: 90, seed: 283 }, [24, 24], 0.95, { bump: 0.8 });
tex('river-rock', 'River Rock', 'gravel', { color: '#8f8a82', palette: ['#9c968c', '#7a766f', '#aaa294', '#666360', '#b8ae9f'], cells: 22, seed: 285 }, [36, 36], 0.8, { bump: 0.9 });
tex('mulch', 'Mulch', 'mulch', { color: '#5a3b26', seed: 287 }, [30, 30], 1, { bump: 0.8 });
tex('mulch-red', 'Red Mulch', 'mulch', { color: '#6e3424', palette: ['#7a3a28', '#5e2c1d', '#874633', '#4c2318'], seed: 289 }, [30, 30], 1, { bump: 0.8 });
tex('mulch-black', 'Black Mulch', 'mulch', { color: '#2c2420', palette: ['#332a25', '#231d19', '#3d332d', '#1b1613'], seed: 291 }, [30, 30], 1, { bump: 0.8 });
tex('dirt', 'Dirt', 'soil', { color: '#7a5c42', color2: '#5f4630', pebbles: 0.3, seed: 293 }, [48, 48], 1, { bump: 0.5 });
tex('sand', 'Sand', 'soil', { color: '#d8c39a', color2: '#c8b08a', pebbles: 0.05, grain: 0.08, ripples: 0.5, seed: 295 }, [60, 60], 1, { bump: 0.4 });
tex('ground-grass', 'Lawn', 'grass', { color: '#5f8a3a', color2: '#8f9a4e', seed: 297 }, [120, 120], 1, { bump: 0.4 });
tex('grass-lush', 'Lush Lawn', 'grass', { color: '#4f8a32', color2: '#6f9a3e', seed: 299 }, [120, 120], 1, { bump: 0.4 });
tex('grass-dry', 'Dry Grass', 'grass', { color: '#9b9a5a', color2: '#c2ac6c', seed: 301 }, [120, 120], 1, { bump: 0.4 });
tex('water', 'Water', 'water', { color: '#4d8fae', color2: '#2c5f7c', seed: 303 }, [96, 96], 0.05, { metalness: 0.1, opacity: 0.85, bump: 0.3 });

// ---------------------------------------------------------------------------
group('Metal');
tex('metal-brushed', 'Brushed Nickel', 'brushed', { color: '#b8b2a6', seed: 311 }, [12, 12], 0.35, { metalness: 0.6 });
tex('metal-stainless', 'Stainless Steel', 'brushed', { color: '#c4c6c6', streak: 0.06, seed: 313 }, [12, 12], 0.3, { metalness: 0.6 });
solid('metal-chrome', 'Polished Chrome', '#e6e8ea', 0.06, { metalness: 0.75 });
solid('metal-black', 'Matte Black', '#262626', 0.45, { metalness: 0.4 });
solid('metal-bronze', 'Oil-Rubbed Bronze', '#5b4632', 0.4, { metalness: 0.6 });
solid('metal-brass', 'Brass', '#c9a54f', 0.3, { metalness: 0.7 });
solid('metal-copper', 'Copper', '#b8714a', 0.35, { metalness: 0.7 });
tex('metal-galvanized', 'Galvanized Steel', 'spangle', { color: '#a9adb0', seed: 315 }, [18, 18], 0.45, { metalness: 0.55 });
tex('metal-aluminum', 'Brushed Aluminum', 'brushed', { color: '#c7cacc', streak: 0.05, seed: 317 }, [12, 12], 0.35, { metalness: 0.6 });
solid('metal-iron', 'Wrought Iron', '#3d3b39', 0.7, { metalness: 0.45 });
solid('metal-gold', 'Polished Gold', '#d4af5a', 0.2, { metalness: 0.75 });
solid('metal-nickel-polished', 'Polished Nickel', '#d6d3cc', 0.12, { metalness: 0.75 });
solid('metal-gunmetal', 'Gunmetal', '#4a4d50', 0.35, { metalness: 0.6 });
solid('metal-white', 'White Powder Coat', '#f0f0ee', 0.45, { metalness: 0.15 });
tex('metal-corten', 'Weathering Steel', 'concrete', { color: '#8a4b2c', stain: 0.25, pits: 0.6, seed: 319 }, [36, 36], 0.8, { metalness: 0.3, bump: 0.2 });

// ---------------------------------------------------------------------------
group('Wood');
const grain = (color: string, color2: string, extra: Params = {}): Params => ({ color, color2, rings: 32, ...extra });
tex('wood-oak', 'Red Oak', 'wood-grain', grain('#b88a5a', '#7d5634', { cathedral: 0.5, seed: 331 }), [36, 36], 0.55, { bump: 0.12 });
tex('wood-maple', 'Maple', 'wood-grain', grain('#dcb98c', '#b98e5f', { seed: 333 }), [36, 36], 0.5, { bump: 0.1 });
tex('wood-cherry', 'Cherry', 'wood-grain', grain('#a5603b', '#6e3a22', { seed: 335 }), [36, 36], 0.5, { bump: 0.1 });
tex('wood-walnut', 'Walnut', 'wood-grain', grain('#6b4a33', '#3b281c', { cathedral: 0.4, seed: 337 }), [36, 36], 0.5, { bump: 0.1 });
tex('wood-pine', 'Pine', 'wood-grain', grain('#ddb27a', '#a8743f', { rings: 20, cathedral: 0.8, seed: 339 }), [36, 36], 0.6, { bump: 0.12 });
tex('wood-cedar', 'Cedar', 'wood-grain', grain('#b97a4c', '#7e4a2c', { rings: 26, seed: 341 }), [36, 36], 0.65, { bump: 0.12 });
tex('wood-teak', 'Teak', 'wood-grain', grain('#a87a44', '#6b4a26', { seed: 343 }), [36, 36], 0.55, { bump: 0.1 });
tex('wood-white-oak', 'White Oak', 'wood-grain', grain('#c9a77d', '#8f714f', { cathedral: 0.5, seed: 345 }), [36, 36], 0.55, { bump: 0.12 });
tex('wood-mahogany', 'Mahogany', 'wood-grain', grain('#7a3b26', '#4a2014', { seed: 347 }), [36, 36], 0.45, { bump: 0.1 });
tex('wood-ash', 'Ash', 'wood-grain', grain('#d8c3a0', '#a88f68', { cathedral: 0.6, seed: 349 }), [36, 36], 0.55, { bump: 0.1 });
tex('wood-ebony', 'Ebony', 'wood-grain', grain('#2e231d', '#17110d', { seed: 351 }), [36, 36], 0.4, { bump: 0.08 });
tex('wood-driftwood', 'Driftwood', 'wood-grain', grain('#a39a8c', '#776e62', { rings: 22, seed: 353 }), [36, 36], 0.8, { bump: 0.15 });

group('Lumber & Sheathing');
tex('lumber-spf', 'SPF Lumber', 'wood-grain', grain('#e2c697', '#c29f6c', { rings: 12, seed: 361 }), [24, 24], 0.85, { bump: 0.1 });
tex('lumber-treated', 'Pressure-Treated Lumber', 'wood-grain', grain('#a99a6b', '#7f7347', { rings: 12, seed: 363 }), [24, 24], 0.85, { bump: 0.1 });
tex('plywood', 'Plywood', 'wood-grain', grain('#d8b98a', '#b08a5c', { rings: 14, cathedral: 1, seed: 365 }), [48, 48], 0.8, { bump: 0.08 });
tex('osb', 'OSB Sheathing', 'osb', { color: '#c8a46e', seed: 367 }, [48, 48], 0.85, { bump: 0.25 });
tex('floor-structure', 'Floor Framing', 'wood-grain', grain('#d9c09a', '#b89a6e', { rings: 10, seed: 369 }), [24, 24], 0.9, { bump: 0.05 });

group('Building Materials');
tex('drywall', 'Drywall', 'fiber', { color: '#ecebe6', style: 'paper', seed: 371 }, [48, 48], 0.95, { bump: 0.05 });
tex('insulation', 'Fiberglass Insulation', 'fiber', { color: '#f0b4ab', style: 'batt', seed: 373 }, [24, 24], 1, { bump: 0.5 });
tex('house-wrap', 'House Wrap', 'fiber', { color: '#f2f3f1', style: 'wrap', seed: 375 }, [36, 36], 0.7, { bump: 0.1 });
tex('cement-board', 'Cement Board', 'concrete', { color: '#bdbab3', stain: 0.05, pits: 0.6, seed: 377 }, [36, 36], 0.9, { bump: 0.15 });
tex('underlayment', 'Roofing Underlayment', 'fiber', { color: '#38393b', style: 'wrap', seed: 379 }, [36, 36], 0.85, { bump: 0.1 });
solid('rigid-foam', 'Rigid Foam Insulation', '#a8c8da', 0.9);

group('Decking');
const deck = (color: string, color2: string, extra: Params = {}): Params => ({ color, color2, rows: 9, boards: 0, jointWidth: 5, joint: '#1e1712', variation: 0.05, ...extra });
tex('decking-composite-brown', 'Composite Decking Brown', 'wood-planks', deck('#6f4f3a', '#4f3626', { seed: 381 }), [51.75, 51.75], 0.7, { bump: 0.35 });
tex('decking-composite-gray', 'Composite Decking Gray', 'wood-planks', deck('#8a8781', '#6b6863', { seed: 383 }), [51.75, 51.75], 0.7, { bump: 0.35 });
tex('decking-cedar', 'Cedar Decking', 'wood-planks', deck('#b87a4e', '#7e4b2c', { boards: 1, variation: 0.18, seed: 385 }), [51.75, 51.75], 0.8, { bump: 0.35 });
tex('decking-ipe', 'Ipe Decking', 'wood-planks', deck('#7a4a2e', '#4e2c19', { boards: 1, variation: 0.16, seed: 387 }), [51.75, 51.75], 0.7, { bump: 0.35 });
tex('decking-treated', 'Pressure-Treated Decking', 'wood-planks', deck('#a99a6b', '#7f7347', { boards: 1, variation: 0.12, seed: 389 }), [51.75, 51.75], 0.85, { bump: 0.35 });

// ---------------------------------------------------------------------------
group('Fabric');
const cloth = (color: string, extra: Params = {}): Params => ({ color, threads: 48, ...extra });
tex('fabric-white', 'White Cotton', 'fabric', cloth('#efede8', { seed: 401 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-linen', 'Natural Linen', 'fabric', cloth('#d9d0bf', { slub: 0.45, threads: 40, seed: 403 }), [3, 3], 0.95, { bump: 0.25 });
tex('fabric-gray', 'Gray Fabric', 'fabric', cloth('#9a9894', { seed: 405 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-charcoal', 'Charcoal Fabric', 'fabric', cloth('#4a4a4c', { seed: 407 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-beige', 'Beige Fabric', 'fabric', cloth('#cdbfa6', { seed: 409 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-navy', 'Navy Fabric', 'fabric', cloth('#2c3850', { seed: 411 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-blue', 'Blue Fabric', 'fabric', cloth('#5b7799', { seed: 413 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-green', 'Green Fabric', 'fabric', cloth('#5f7357', { seed: 415 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-red', 'Red Fabric', 'fabric', cloth('#9b3832', { seed: 417 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-mustard', 'Mustard Fabric', 'fabric', cloth('#c99a3a', { seed: 419 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-cream', 'Cream Fabric', 'fabric', cloth('#ece4d3', { seed: 421 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-blush', 'Blush Fabric', 'fabric', cloth('#e1b9ae', { seed: 423 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-teal', 'Teal Fabric', 'fabric', cloth('#2f6f72', { seed: 425 }), [3, 3], 0.95, { bump: 0.2 });
tex('fabric-tweed', 'Brown Tweed', 'fabric', cloth('#7d7468', { color2: '#5a5249', weave: 'twill', slub: 0.4, seed: 427 }), [3, 3], 0.95, { bump: 0.3, color: '#6c645a' });
tex('fabric-chambray', 'Chambray', 'fabric', cloth('#6f86a3', { color2: '#e6e8ea', seed: 429 }), [3, 3], 0.95, { bump: 0.2, color: '#a9b6c6' });
tex('fabric-awning-stripe', 'Awning Stripe', 'wallpaper-stripes', { color: '#f2efe8', color2: '#3d5a80', stripes: 4, seed: 431 }, [12, 12], 0.9, { color: '#98a5b4' });
tex('velvet-green', 'Green Velvet', 'velvet', { color: '#2f5d4a', seed: 433 }, [24, 24], 0.8, { bump: 0.05 });
tex('velvet-blue', 'Blue Velvet', 'velvet', { color: '#2d4670', seed: 435 }, [24, 24], 0.8, { bump: 0.05 });
tex('velvet-rose', 'Rose Velvet', 'velvet', { color: '#b77a7f', seed: 437 }, [24, 24], 0.8, { bump: 0.05 });
tex('velvet-mustard', 'Mustard Velvet', 'velvet', { color: '#c08e2e', seed: 439 }, [24, 24], 0.8, { bump: 0.05 });

group('Leather');
tex('leather-brown', 'Brown Leather', 'leather', { color: '#6b4128', seed: 451 }, [8, 8], 0.55, { bump: 0.4 });
tex('leather-black', 'Black Leather', 'leather', { color: '#1f1d1c', seed: 453 }, [8, 8], 0.5, { bump: 0.4 });
tex('leather-cognac', 'Cognac Leather', 'leather', { color: '#9a5a2e', seed: 455 }, [8, 8], 0.55, { bump: 0.4 });
tex('leather-white', 'White Leather', 'leather', { color: '#efeae0', seed: 457 }, [8, 8], 0.5, { bump: 0.4 });
tex('leather-tan', 'Tan Leather', 'leather', { color: '#b4855a', seed: 459 }, [8, 8], 0.55, { bump: 0.4 });
tex('leather-gray', 'Gray Leather', 'leather', { color: '#6f6b67', seed: 461 }, [8, 8], 0.55, { bump: 0.4 });

group('Plastic & Ceramic');
solid('plastic-white', 'White Plastic', '#f4f4f2', 0.35);
solid('plastic-black', 'Black Plastic', '#1e1e1f', 0.35);
solid('plastic-gray', 'Gray Plastic', '#8e9092', 0.35);
solid('acrylic-clear', 'Clear Acrylic', '#eef6f8', 0.08, { opacity: 0.4, doubleSided: true });
solid('porcelain-white', 'White Porcelain', '#fafaf8', 0.1);
solid('porcelain-biscuit', 'Biscuit Porcelain', '#efe6d6', 0.1);
solid('ceramic-white', 'White Ceramic', '#f3f1ec', 0.2);
solid('ceramic-black', 'Black Ceramic', '#232323', 0.2);
solid('rubber-black', 'Black Rubber', '#1b1b1b', 0.9);

group('Nature');
tex('foliage-green', 'Green Foliage', 'foliage', { color: '#4f7a35', seed: 471 }, [24, 24], 0.8, { bump: 0.7 });
tex('foliage-dark', 'Dark Foliage', 'foliage', { color: '#2f5228', palette: ['#2f5228', '#25451f', '#3c6131', '#1d3a19', '#466c37'], seed: 473 }, [24, 24], 0.8, { bump: 0.7 });
tex('foliage-autumn', 'Autumn Foliage', 'foliage', { color: '#b5652a', palette: ['#c46b2b', '#a8432b', '#d99a3a', '#8a5a2a', '#b8862f'], seed: 475 }, [24, 24], 0.8, { bump: 0.7 });
tex('foliage-flowering', 'Flowering Foliage', 'foliage', { color: '#4f7a35', flowers: ['#f2c4d0', '#ffffff', '#e78aa8', '#f5e27a'], density: 0.45, seed: 477 }, [24, 24], 0.8, { bump: 0.7, color: '#7d8f5c' });
tex('foliage-light', 'Light Green Foliage', 'foliage', { color: '#7aa34a', palette: ['#7aa34a', '#6a9440', '#8db45a', '#5f8838', '#9cbf68'], seed: 479 }, [24, 24], 0.8, { bump: 0.7 });
tex('foliage-conifer', 'Conifer', 'foliage', { color: '#3c5f4c', palette: ['#3c5f4c', '#2f4f3f', '#4a6e57', '#26443a'], cells: 60, seed: 481 }, [18, 18], 0.85, { bump: 0.7 });
tex('bark-brown', 'Brown Bark', 'bark', { color: '#6e5440', color2: '#3a2c21', seed: 483 }, [24, 36], 0.95, { bump: 1 });
tex('bark-gray', 'Gray Bark', 'bark', { color: '#7f7a73', color2: '#4a4642', seed: 485 }, [24, 36], 0.95, { bump: 1 });
tex('bark-birch', 'Birch Bark', 'bark', { color: '#e8e4dc', color2: '#3a3634', style: 'birch', seed: 487 }, [24, 36], 0.9, { bump: 0.6 });

group('Lighting');
solid('light-bulb', 'Light Bulb (Warm White)', '#fff6e5', 0.3, { emissive: '#ffe2b0', emissiveIntensity: 2 });
solid('light-diffuser', 'Light Diffuser (Soft)', '#fbf8f2', 0.6, { emissive: '#fff0d8', emissiveIntensity: 0.9, opacity: 0.92 });
solid('light-led-cool', 'LED Cool White', '#eef4ff', 0.3, { emissive: '#e3ecff', emissiveIntensity: 2 });
solid('light-amber', 'Amber Glow', '#ffd59a', 0.4, { emissive: '#ffb25a', emissiveIntensity: 1.5 });

group('Wallpaper');
tex('wallpaper-stripe-cream', 'Cream Stripe', 'wallpaper-stripes', { color: '#ece6d8', color2: '#d9cdb2', stripes: 6, seed: 501 }, [24, 24], 0.85, { color: '#e2d9c5' });
tex('wallpaper-stripe-blue', 'Blue Stripe', 'wallpaper-stripes', { color: '#eef1f3', color2: '#a8bccd', stripes: 8, ratio: 0.4, seed: 503 }, [24, 24], 0.85, { color: '#cfd9e2' });
tex('wallpaper-stripe-green', 'Green Stripe', 'wallpaper-stripes', { color: '#e7ebe0', color2: '#9bab8c', stripes: 6, seed: 505 }, [24, 24], 0.85, { color: '#c1cbb6' });
tex('wallpaper-pinstripe', 'Gray Pinstripe', 'wallpaper-stripes', { color: '#f1efe9', color2: '#7a8a99', stripes: 12, pinstripe: true, seed: 507 }, [24, 24], 0.85);
tex('wallpaper-damask-gold', 'Gold Damask', 'damask', { color: '#e9e1cd', color2: '#cdbb8f', seed: 509 }, [21, 21], 0.8, { color: '#ddd0b0' });
tex('wallpaper-damask-gray', 'Gray Damask', 'damask', { color: '#dcdcd8', color2: '#b7b7b3', seed: 511 }, [21, 21], 0.8, { color: '#cbcbc7' });
tex('wallpaper-damask-navy', 'Navy Damask', 'damask', { color: '#26324a', color2: '#3a4a68', seed: 513 }, [21, 21], 0.8, { color: '#2f3d58' });
tex('wallpaper-grasscloth', 'Natural Grasscloth', 'grasscloth', { color: '#c8b998', seed: 515 }, [36, 36], 0.9, { bump: 0.2 });
tex('wallpaper-grasscloth-gray', 'Gray Grasscloth', 'grasscloth', { color: '#a9a69c', seed: 517 }, [36, 36], 0.9, { bump: 0.2 });

/** Every material in the library, in display order. */
export const LIBRARY: readonly MaterialDef[] = LIB;

/** Top-level category names in display order. */
export function libraryCategories(): string[] {
  const seen: string[] = [];
  for (const m of LIB) {
    const top = m.category.split('/')[0];
    if (!seen.includes(top)) seen.push(top);
  }
  return seen;
}
