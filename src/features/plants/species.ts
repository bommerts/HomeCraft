// The plant library: species with horticultural data (hardiness zones, sun,
// water, mature size, growth, bloom) used by the catalog, the Plant Chooser,
// growth over time, schedules and estimates. Sizes are inches.

export type PlantType = 'deciduous-tree' | 'evergreen-tree' | 'palm' | 'shrub' | 'perennial' | 'grass' | 'groundcover';

/** The 3D/2D form generator to use. */
export type PlantForm =
  | 'round'
  | 'oval'
  | 'spreading'
  | 'weeping'
  | 'conical'
  | 'pine'
  | 'columnar'
  | 'palm-fan'
  | 'palm-feather'
  | 'mound'
  | 'upright-shrub'
  | 'grass'
  | 'hosta'
  | 'fern'
  | 'spiky'
  | 'strappy'
  | 'clump-flower'
  | 'mat';

export type Sun = 'full' | 'part' | 'shade';
export type Water = 'low' | 'medium' | 'high';

export interface Species {
  id: string;
  name: string;
  botanical: string;
  /** Library path under Plants. */
  category: string;
  type: PlantType;
  form: PlantForm;
  evergreen: boolean;
  /** USDA hardiness zones (min, max). */
  zones: [number, number];
  sun: Sun[];
  water: Water;
  /** Mature height and spread. */
  height: number;
  spread: number;
  /** Size when planted (age 0). */
  start: { height: number; spread: number };
  /** Years from planting to mature size. */
  years: number;
  growth: 'slow' | 'medium' | 'fast';
  bloom?: { season: string; color: string };
  /** Material ids. */
  foliage: string;
  bark?: string;
  flower?: string;
  fall?: string;
  description: string;
}

const ft = (n: number): number => Math.round(n * 12);

const T_DEC = 'Plants/Trees/Deciduous';
const T_EVG = 'Plants/Trees/Evergreen';
const T_PALM = 'Plants/Trees/Palms';
const SHRUB = 'Plants/Shrubs';
const PER = 'Plants/Perennials & Grasses';
const GC = 'Plants/Groundcover';

export const SPECIES: Species[] = [
  // Deciduous trees
  {
    id: 'red-oak', name: 'Red Oak', botanical: 'Quercus rubra', category: T_DEC, type: 'deciduous-tree', form: 'round', evergreen: false,
    zones: [3, 8], sun: ['full'], water: 'medium', height: ft(65), spread: ft(50), start: { height: ft(8), spread: ft(3) }, years: 30, growth: 'medium',
    foliage: 'foliage-green', bark: 'bark-brown', fall: 'Russet red',
    description: 'A large, long-lived shade tree with a broad rounded crown and lobed leaves that turn russet red in fall.',
  },
  {
    id: 'sugar-maple', name: 'Sugar Maple', botanical: 'Acer saccharum', category: T_DEC, type: 'deciduous-tree', form: 'oval', evergreen: false,
    zones: [3, 8], sun: ['full', 'part'], water: 'medium', height: ft(60), spread: ft(40), start: { height: ft(8), spread: ft(3) }, years: 30, growth: 'medium',
    foliage: 'foliage-green', bark: 'bark-gray', fall: 'Brilliant orange and red',
    description: 'A classic upright-oval shade tree, famous for its brilliant orange and red fall color.',
  },
  {
    id: 'japanese-maple', name: 'Japanese Maple', botanical: 'Acer palmatum', category: T_DEC, type: 'deciduous-tree', form: 'spreading', evergreen: false,
    zones: [5, 8], sun: ['part'], water: 'medium', height: ft(20), spread: ft(20), start: { height: ft(4), spread: ft(2.5) }, years: 15, growth: 'slow',
    foliage: 'foliage-red', bark: 'bark-gray', fall: 'Scarlet',
    description: 'A graceful small ornamental tree with delicate, deep red palmate leaves and a layered, spreading habit.',
  },
  {
    id: 'paper-birch', name: 'Paper Birch', botanical: 'Betula papyrifera', category: T_DEC, type: 'deciduous-tree', form: 'oval', evergreen: false,
    zones: [2, 7], sun: ['full', 'part'], water: 'high', height: ft(50), spread: ft(30), start: { height: ft(8), spread: ft(3) }, years: 20, growth: 'fast',
    foliage: 'foliage-light', bark: 'bark-white', fall: 'Golden yellow',
    description: 'A fast-growing tree with striking chalk-white peeling bark and light green leaves that turn yellow in fall.',
  },
  {
    id: 'dogwood', name: 'Flowering Dogwood', botanical: 'Cornus florida', category: T_DEC, type: 'deciduous-tree', form: 'spreading', evergreen: false,
    zones: [5, 9], sun: ['part', 'full'], water: 'medium', height: ft(25), spread: ft(25), start: { height: ft(5), spread: ft(2.5) }, years: 15, growth: 'slow',
    bloom: { season: 'Spring', color: 'White' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Red-purple',
    description: 'A beloved small understory tree covered in white bracts in spring, with red berries and red-purple fall color.',
  },
  {
    id: 'kwanzan-cherry', name: 'Kwanzan Cherry', botanical: "Prunus serrulata 'Kwanzan'", category: T_DEC, type: 'deciduous-tree', form: 'spreading', evergreen: false,
    zones: [5, 9], sun: ['full'], water: 'medium', height: ft(30), spread: ft(25), start: { height: ft(6), spread: ft(2.5) }, years: 15, growth: 'medium',
    bloom: { season: 'Spring', color: 'Pink' }, foliage: 'foliage-green', bark: 'bark-brown', flower: 'flower-pink', fall: 'Bronze',
    description: 'A vase-shaped flowering cherry with masses of double pink blossoms in mid spring.',
  },
  {
    id: 'saucer-magnolia', name: 'Saucer Magnolia', botanical: 'Magnolia × soulangeana', category: T_DEC, type: 'deciduous-tree', form: 'round', evergreen: false,
    zones: [4, 9], sun: ['full', 'part'], water: 'medium', height: ft(25), spread: ft(25), start: { height: ft(5), spread: ft(3) }, years: 15, growth: 'medium',
    bloom: { season: 'Early spring', color: 'Pink and white' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-pink',
    description: 'A low-branched, rounded tree with large goblet-shaped pink and white flowers before the leaves emerge.',
  },
  {
    id: 'weeping-willow', name: 'Weeping Willow', botanical: 'Salix babylonica', category: T_DEC, type: 'deciduous-tree', form: 'weeping', evergreen: false,
    zones: [6, 8], sun: ['full'], water: 'high', height: ft(40), spread: ft(40), start: { height: ft(8), spread: ft(4) }, years: 15, growth: 'fast',
    foliage: 'foliage-light', bark: 'bark-brown', fall: 'Yellow',
    description: 'A fast-growing tree with long, sweeping pendulous branches; best near water with room to spread.',
  },
  // Evergreen trees
  {
    id: 'white-pine', name: 'Eastern White Pine', botanical: 'Pinus strobus', category: T_EVG, type: 'evergreen-tree', form: 'pine', evergreen: true,
    zones: [3, 8], sun: ['full'], water: 'medium', height: ft(70), spread: ft(30), start: { height: ft(6), spread: ft(3) }, years: 30, growth: 'fast',
    foliage: 'foliage-dark', bark: 'bark-brown',
    description: 'A tall, fast-growing pine with soft blue-green needles and open, horizontal tiers of branches.',
  },
  {
    id: 'blue-spruce', name: 'Colorado Blue Spruce', botanical: "Picea pungens 'Glauca'", category: T_EVG, type: 'evergreen-tree', form: 'conical', evergreen: true,
    zones: [2, 7], sun: ['full'], water: 'medium', height: ft(50), spread: ft(20), start: { height: ft(5), spread: ft(3) }, years: 30, growth: 'slow',
    foliage: 'foliage-blue', bark: 'bark-gray',
    description: 'A formal, densely pyramidal conifer with stiff, silvery blue needles.',
  },
  {
    id: 'fraser-fir', name: 'Fraser Fir', botanical: 'Abies fraseri', category: T_EVG, type: 'evergreen-tree', form: 'conical', evergreen: true,
    zones: [4, 7], sun: ['full', 'part'], water: 'medium', height: ft(40), spread: ft(20), start: { height: ft(5), spread: ft(2.5) }, years: 25, growth: 'slow',
    foliage: 'foliage-dark', bark: 'bark-gray',
    description: 'A narrow pyramidal fir with soft, dark green needles; the classic Christmas tree shape.',
  },
  {
    id: 'arborvitae', name: 'Emerald Green Arborvitae', botanical: "Thuja occidentalis 'Smaragd'", category: T_EVG, type: 'evergreen-tree', form: 'columnar', evergreen: true,
    zones: [3, 8], sun: ['full', 'part'], water: 'medium', height: ft(14), spread: ft(4), start: { height: ft(5), spread: ft(1.5) }, years: 10, growth: 'medium',
    foliage: 'foliage-green', bark: 'bark-brown',
    description: 'A narrow, columnar evergreen ideal for privacy screens and hedges.',
  },
  {
    id: 'southern-magnolia', name: 'Southern Magnolia', botanical: 'Magnolia grandiflora', category: T_EVG, type: 'evergreen-tree', form: 'oval', evergreen: true,
    zones: [6, 10], sun: ['full', 'part'], water: 'medium', height: ft(60), spread: ft(35), start: { height: ft(6), spread: ft(3) }, years: 25, growth: 'medium',
    bloom: { season: 'Summer', color: 'White' }, foliage: 'foliage-dark', bark: 'bark-gray', flower: 'flower-white',
    description: 'A stately broadleaf evergreen with glossy leathery leaves and huge, fragrant white summer flowers.',
  },
  // Palms
  {
    id: 'cabbage-palm', name: 'Cabbage Palm', botanical: 'Sabal palmetto', category: T_PALM, type: 'palm', form: 'palm-fan', evergreen: true,
    zones: [8, 11], sun: ['full', 'part'], water: 'low', height: ft(40), spread: ft(12), start: { height: ft(8), spread: ft(6) }, years: 20, growth: 'slow',
    foliage: 'foliage-green', bark: 'bark-gray',
    description: 'A hardy, salt-tolerant fan palm with a rounded crown of large costapalmate leaves.',
  },
  {
    id: 'queen-palm', name: 'Queen Palm', botanical: 'Syagrus romanzoffiana', category: T_PALM, type: 'palm', form: 'palm-feather', evergreen: true,
    zones: [9, 11], sun: ['full'], water: 'medium', height: ft(40), spread: ft(20), start: { height: ft(8), spread: ft(6) }, years: 15, growth: 'fast',
    foliage: 'foliage-green', bark: 'bark-gray',
    description: 'A tall, elegant feather palm with a smooth gray trunk and arching, glossy fronds.',
  },
  {
    id: 'mexican-fan-palm', name: 'Mexican Fan Palm', botanical: 'Washingtonia robusta', category: T_PALM, type: 'palm', form: 'palm-fan', evergreen: true,
    zones: [8, 11], sun: ['full'], water: 'low', height: ft(70), spread: ft(12), start: { height: ft(8), spread: ft(5) }, years: 20, growth: 'fast',
    foliage: 'foliage-green', bark: 'bark-brown',
    description: 'A very tall, slender fan palm with a compact crown of bright green fan-shaped leaves.',
  },
  {
    id: 'pygmy-date-palm', name: 'Pygmy Date Palm', botanical: 'Phoenix roebelenii', category: T_PALM, type: 'palm', form: 'palm-feather', evergreen: true,
    zones: [10, 11], sun: ['full', 'part'], water: 'medium', height: ft(10), spread: ft(8), start: { height: ft(3), spread: ft(3) }, years: 10, growth: 'slow',
    foliage: 'foliage-green', bark: 'bark-brown',
    description: 'A small, finely textured feather palm, perfect for patios, entries and containers.',
  },
  // Shrubs
  {
    id: 'boxwood', name: 'Boxwood', botanical: "Buxus 'Green Velvet'", category: SHRUB, type: 'shrub', form: 'mound', evergreen: true,
    zones: [5, 8], sun: ['full', 'part', 'shade'], water: 'medium', height: ft(3), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 8, growth: 'slow',
    foliage: 'foliage-dark',
    description: 'A dense, rounded evergreen shrub with small glossy leaves; the classic formal hedge and foundation plant.',
  },
  {
    id: 'hydrangea', name: 'Bigleaf Hydrangea', botanical: 'Hydrangea macrophylla', category: SHRUB, type: 'shrub', form: 'mound', evergreen: false,
    zones: [5, 9], sun: ['part'], water: 'high', height: ft(5), spread: ft(5), start: { height: ft(1.5), spread: ft(1.5) }, years: 4, growth: 'fast',
    bloom: { season: 'Summer', color: 'Blue' }, foliage: 'foliage-green', flower: 'flower-blue',
    description: 'A rounded shrub with large, coarse leaves and big mophead flower clusters in blue or pink.',
  },
  {
    id: 'azalea', name: 'Azalea', botanical: "Rhododendron 'Encore'", category: SHRUB, type: 'shrub', form: 'mound', evergreen: true,
    zones: [6, 9], sun: ['part'], water: 'medium', height: ft(4), spread: ft(4), start: { height: ft(1), spread: ft(1) }, years: 6, growth: 'medium',
    bloom: { season: 'Spring and fall', color: 'Pink' }, foliage: 'foliage-dark', flower: 'flower-pink',
    description: 'A compact evergreen azalea smothered in pink blooms in spring and again in fall.',
  },
  {
    id: 'blue-point-juniper', name: 'Blue Point Juniper', botanical: "Juniperus chinensis 'Blue Point'", category: SHRUB, type: 'shrub', form: 'conical', evergreen: true,
    zones: [4, 9], sun: ['full'], water: 'low', height: ft(10), spread: ft(5), start: { height: ft(2.5), spread: ft(1.5) }, years: 10, growth: 'slow',
    foliage: 'foliage-blue', bark: 'bark-brown',
    description: 'A dense, pyramidal juniper with blue-green scale-like foliage; tough and drought tolerant.',
  },
  {
    id: 'lilac', name: 'Common Lilac', botanical: 'Syringa vulgaris', category: SHRUB, type: 'shrub', form: 'upright-shrub', evergreen: false,
    zones: [3, 7], sun: ['full'], water: 'medium', height: ft(12), spread: ft(8), start: { height: ft(3), spread: ft(2) }, years: 8, growth: 'medium',
    bloom: { season: 'Spring', color: 'Lilac purple' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-purple',
    description: 'An old-fashioned upright shrub with heart-shaped leaves and intensely fragrant purple flower panicles.',
  },
  {
    id: 'knock-out-rose', name: 'Knock Out Rose', botanical: "Rosa 'Radrazz'", category: SHRUB, type: 'shrub', form: 'mound', evergreen: false,
    zones: [5, 10], sun: ['full'], water: 'medium', height: ft(4), spread: ft(4), start: { height: ft(1.5), spread: ft(1.5) }, years: 3, growth: 'fast',
    bloom: { season: 'Spring to frost', color: 'Red' }, foliage: 'foliage-green', flower: 'flower-red',
    description: 'A disease-resistant shrub rose that blooms in cherry red from spring until frost.',
  },
  // Perennials and grasses
  {
    id: 'hosta', name: 'Hosta', botanical: 'Hosta sieboldiana', category: PER, type: 'perennial', form: 'hosta', evergreen: false,
    zones: [3, 9], sun: ['shade', 'part'], water: 'medium', height: ft(2), spread: ft(3), start: { height: ft(0.6), spread: ft(1) }, years: 3, growth: 'medium',
    bloom: { season: 'Summer', color: 'Lavender' }, foliage: 'foliage-blue', flower: 'flower-purple',
    description: 'A shade-loving perennial grown for its bold, heart-shaped blue-green leaves.',
  },
  {
    id: 'feather-reed-grass', name: 'Feather Reed Grass', botanical: "Calamagrostis × acutiflora 'Karl Foerster'", category: PER, type: 'grass', form: 'grass', evergreen: false,
    zones: [4, 9], sun: ['full'], water: 'medium', height: ft(5), spread: ft(2), start: { height: ft(1.5), spread: ft(1) }, years: 2, growth: 'fast',
    bloom: { season: 'Summer', color: 'Wheat' }, foliage: 'foliage-light', flower: 'grass-plume',
    description: 'A strongly upright ornamental grass with feathery wheat-colored plumes from summer into winter.',
  },
  {
    id: 'fountain-grass', name: 'Fountain Grass', botanical: 'Pennisetum alopecuroides', category: PER, type: 'grass', form: 'grass', evergreen: false,
    zones: [5, 9], sun: ['full'], water: 'low', height: ft(3), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 2, growth: 'fast',
    bloom: { season: 'Late summer', color: 'Cream' }, foliage: 'foliage-green', flower: 'grass-plume',
    description: 'A mounding grass with arching leaves and soft, bottlebrush flower plumes in late summer.',
  },
  {
    id: 'lavender', name: 'English Lavender', botanical: 'Lavandula angustifolia', category: PER, type: 'perennial', form: 'spiky', evergreen: true,
    zones: [5, 9], sun: ['full'], water: 'low', height: ft(2), spread: ft(2), start: { height: ft(0.5), spread: ft(0.6) }, years: 2, growth: 'medium',
    bloom: { season: 'Summer', color: 'Purple' }, foliage: 'foliage-blue', flower: 'flower-purple',
    description: 'A fragrant, drought-tolerant subshrub with silvery foliage and spikes of purple flowers.',
  },
  {
    id: 'daylily', name: 'Daylily', botanical: "Hemerocallis 'Stella de Oro'", category: PER, type: 'perennial', form: 'strappy', evergreen: false,
    zones: [3, 9], sun: ['full', 'part'], water: 'low', height: ft(1.5), spread: ft(2), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'fast',
    bloom: { season: 'Summer', color: 'Golden yellow' }, foliage: 'foliage-green', flower: 'flower-yellow',
    description: 'A tough, reblooming perennial with grassy leaves and golden trumpet flowers all summer.',
  },
  {
    id: 'ostrich-fern', name: 'Ostrich Fern', botanical: 'Matteuccia struthiopteris', category: PER, type: 'perennial', form: 'fern', evergreen: false,
    zones: [2, 8], sun: ['shade', 'part'], water: 'high', height: ft(4), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 3, growth: 'medium',
    foliage: 'foliage-light',
    description: 'A large, vase-shaped fern with feathery plume-like fronds for moist, shady spots.',
  },
  {
    id: 'coneflower', name: 'Purple Coneflower', botanical: 'Echinacea purpurea', category: PER, type: 'perennial', form: 'clump-flower', evergreen: false,
    zones: [3, 9], sun: ['full'], water: 'low', height: ft(3), spread: ft(2), start: { height: ft(0.75), spread: ft(0.75) }, years: 2, growth: 'fast',
    bloom: { season: 'Summer', color: 'Purple-pink' }, foliage: 'foliage-green', flower: 'flower-pink',
    description: 'A native prairie perennial with daisy-like purple-pink flowers that attract pollinators.',
  },
  // Groundcover
  {
    id: 'creeping-phlox', name: 'Creeping Phlox', botanical: 'Phlox subulata', category: GC, type: 'groundcover', form: 'mat', evergreen: true,
    zones: [3, 9], sun: ['full'], water: 'low', height: 6, spread: ft(2), start: { height: 2, spread: 6 }, years: 2, growth: 'fast',
    bloom: { season: 'Spring', color: 'Pink-purple' }, foliage: 'foliage-green', flower: 'flower-purple',
    description: 'A low, spreading mat of needle-like foliage covered in pink-purple flowers in spring.',
  },
  {
    id: 'pachysandra', name: 'Pachysandra', botanical: 'Pachysandra terminalis', category: GC, type: 'groundcover', form: 'mat', evergreen: true,
    zones: [4, 8], sun: ['shade', 'part'], water: 'medium', height: 8, spread: ft(1.5), start: { height: 3, spread: 6 }, years: 3, growth: 'medium',
    foliage: 'foliage-dark',
    description: 'A dependable evergreen groundcover for deep shade with whorls of glossy dark leaves.',
  },
  {
    id: 'creeping-juniper', name: 'Creeping Juniper', botanical: "Juniperus horizontalis 'Blue Rug'", category: GC, type: 'groundcover', form: 'mat', evergreen: true,
    zones: [3, 9], sun: ['full'], water: 'low', height: 6, spread: ft(6), start: { height: 3, spread: ft(1) }, years: 6, growth: 'medium',
    foliage: 'foliage-blue',
    description: 'A flat, trailing juniper forming a dense silver-blue carpet; great on slopes.',
  },
  {
    id: 'ajuga', name: 'Bugleweed', botanical: 'Ajuga reptans', category: GC, type: 'groundcover', form: 'mat', evergreen: true,
    zones: [3, 9], sun: ['part', 'shade'], water: 'medium', height: 6, spread: ft(1.5), start: { height: 2, spread: 6 }, years: 2, growth: 'fast',
    bloom: { season: 'Spring', color: 'Blue' }, foliage: 'foliage-dark', flower: 'flower-blue',
    description: 'A fast-spreading groundcover with bronze-green rosettes and short spikes of blue spring flowers.',
  },
];

const byId = new Map(SPECIES.map((s) => [s.id, s]));
const byCatalog = new Map(SPECIES.map((s) => [catalogIdOf(s), s]));

export function catalogIdOf(s: Species): string {
  return `plant-${s.id}`;
}

export function speciesById(id: string): Species | undefined {
  return byId.get(id);
}

/** The species of a library item id, if it is a plant. */
export function speciesOfCatalog(catalogId: string): Species | undefined {
  return byCatalog.get(catalogId);
}

export const TYPE_LABEL: Record<PlantType, string> = {
  'deciduous-tree': 'Deciduous tree',
  'evergreen-tree': 'Evergreen tree',
  palm: 'Palm',
  shrub: 'Shrub',
  perennial: 'Perennial',
  grass: 'Ornamental grass',
  groundcover: 'Groundcover',
};

export const SUN_LABEL: Record<Sun, string> = { full: 'Full sun', part: 'Part shade', shade: 'Shade' };
export const WATER_LABEL: Record<Water, string> = { low: 'Low', medium: 'Medium', high: 'High' };
