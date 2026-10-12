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
  /** Special characteristics (Plant Chooser): native, drought tolerant, deer resistant, fragrant, attracts pollinators, salt tolerant... */
  traits?: string[];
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
  ...MORE_SPECIES(),
];

/** The wider catalogue: regional trees, conifers, palms, shrubs, perennials, grasses and groundcovers. */
function MORE_SPECIES(): Species[] {
  type Row = Omit<Species, 'category' | 'start'> & { start?: Species['start'] };
  const cat: Record<PlantType, string> = {
    'deciduous-tree': T_DEC,
    'evergreen-tree': T_EVG,
    palm: T_PALM,
    shrub: SHRUB,
    perennial: PER,
    grass: PER,
    groundcover: GC,
  };
  const rows: Row[] = [
    // Deciduous trees
    { id: 'white-oak', name: 'White Oak', botanical: 'Quercus alba', type: 'deciduous-tree', form: 'round', evergreen: false, zones: [3, 9], sun: ['full'], water: 'medium', height: ft(80), spread: ft(80), years: 40, growth: 'slow', foliage: 'foliage-green', bark: 'bark-gray', fall: 'Wine red', traits: ['native'], description: 'A majestic, long-lived native oak with a broad, rounded crown and rounded leaf lobes that turn wine red in fall.' },
    { id: 'red-maple', name: 'Red Maple', botanical: "Acer rubrum 'October Glory'", type: 'deciduous-tree', form: 'oval', evergreen: false, zones: [3, 9], sun: ['full', 'part'], water: 'medium', height: ft(50), spread: ft(35), years: 20, growth: 'fast', foliage: 'foliage-green', bark: 'bark-gray', fall: 'Brilliant red', traits: ['native'], description: 'A fast-growing, adaptable shade tree with red twigs and dependable brilliant red fall color.' },
    { id: 'river-birch', name: 'River Birch', botanical: "Betula nigra 'Heritage'", type: 'deciduous-tree', form: 'oval', evergreen: false, zones: [4, 9], sun: ['full', 'part'], water: 'high', height: ft(50), spread: ft(35), years: 20, growth: 'fast', foliage: 'foliage-light', bark: 'bark-white', fall: 'Yellow', traits: ['native'], description: 'A heat-tolerant birch with salmon to cream exfoliating bark, often grown with several trunks; good in wet sites.' },
    { id: 'redbud', name: 'Eastern Redbud', botanical: 'Cercis canadensis', type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [4, 9], sun: ['full', 'part'], water: 'medium', height: ft(25), spread: ft(30), start: { height: ft(5), spread: ft(2.5) }, years: 15, growth: 'medium', bloom: { season: 'Early spring', color: 'Pink' }, foliage: 'foliage-green', bark: 'bark-brown', flower: 'flower-pink', fall: 'Yellow', traits: ['native', 'attracts pollinators'], description: 'A small native tree whose bare branches are covered in rosy-pink flowers in early spring, with heart-shaped leaves.' },
    { id: 'crape-myrtle', name: 'Crape Myrtle', botanical: "Lagerstroemia indica 'Natchez'", type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [7, 10], sun: ['full'], water: 'low', height: ft(20), spread: ft(15), start: { height: ft(5), spread: ft(2) }, years: 10, growth: 'fast', bloom: { season: 'Summer', color: 'Watermelon red' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-red', fall: 'Orange-red', traits: ['drought tolerant'], description: 'A multi-trunk southern favorite with crinkled summer flower panicles, smooth mottled bark and orange-red fall color.' },
    { id: 'ginkgo', name: 'Ginkgo', botanical: "Ginkgo biloba 'Autumn Gold'", type: 'deciduous-tree', form: 'oval', evergreen: false, zones: [4, 8], sun: ['full'], water: 'medium', height: ft(50), spread: ft(30), years: 30, growth: 'slow', foliage: 'foliage-light', bark: 'bark-gray', fall: 'Golden yellow', traits: ['urban tolerant'], description: 'An ancient, pest-free tree with fan-shaped leaves that turn a clear butter yellow in fall; a male, fruitless selection.' },
    { id: 'honey-locust', name: 'Thornless Honey Locust', botanical: 'Gleditsia triacanthos var. inermis', type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [4, 8], sun: ['full'], water: 'low', height: ft(45), spread: ft(40), years: 20, growth: 'fast', foliage: 'foliage-light', bark: 'bark-brown', fall: 'Yellow', traits: ['drought tolerant', 'urban tolerant'], description: 'A tough, fast shade tree with fine, lacy leaflets that cast dappled shade and need little cleanup.' },
    { id: 'linden', name: 'American Linden', botanical: 'Tilia americana', type: 'deciduous-tree', form: 'oval', evergreen: false, zones: [3, 8], sun: ['full', 'part'], water: 'medium', height: ft(70), spread: ft(40), years: 30, growth: 'medium', bloom: { season: 'Early summer', color: 'Cream' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Yellow', traits: ['native', 'fragrant', 'attracts pollinators'], description: 'A large native shade tree with heart-shaped leaves and fragrant early-summer flowers loved by bees.' },
    { id: 'tulip-tree', name: 'Tulip Tree', botanical: 'Liriodendron tulipifera', type: 'deciduous-tree', form: 'oval', evergreen: false, zones: [4, 9], sun: ['full'], water: 'medium', height: ft(90), spread: ft(40), years: 30, growth: 'fast', bloom: { season: 'Late spring', color: 'Yellow-green' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-yellow', fall: 'Golden yellow', traits: ['native'], description: 'A tall, straight native tree with tulip-shaped leaves and green-and-orange tulip-like flowers high in the crown.' },
    { id: 'serviceberry', name: 'Serviceberry', botanical: "Amelanchier × grandiflora 'Autumn Brilliance'", type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [4, 9], sun: ['full', 'part'], water: 'medium', height: ft(20), spread: ft(20), start: { height: ft(5), spread: ft(2) }, years: 12, growth: 'medium', bloom: { season: 'Early spring', color: 'White' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Orange-red', traits: ['native', 'attracts birds'], description: 'A multi-season small tree: white spring flowers, edible summer berries for birds and brilliant fall color.' },
    { id: 'bald-cypress', name: 'Bald Cypress', botanical: 'Taxodium distichum', type: 'deciduous-tree', form: 'conical', evergreen: false, zones: [4, 10], sun: ['full'], water: 'high', height: ft(60), spread: ft(25), years: 30, growth: 'medium', foliage: 'foliage-light', bark: 'bark-brown', fall: 'Russet', traits: ['native'], description: 'A deciduous conifer with soft, feathery needles that turn russet and drop in fall; thrives in wet or dry soil.' },
    { id: 'zelkova', name: 'Japanese Zelkova', botanical: "Zelkova serrata 'Green Vase'", type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [5, 8], sun: ['full'], water: 'medium', height: ft(60), spread: ft(45), years: 25, growth: 'fast', foliage: 'foliage-green', bark: 'bark-gray', fall: 'Rusty orange', traits: ['urban tolerant'], description: 'A vase-shaped street and shade tree, a durable stand-in for the American elm.' },
    { id: 'jacaranda', name: 'Jacaranda', botanical: 'Jacaranda mimosifolia', type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [10, 11], sun: ['full'], water: 'medium', height: ft(40), spread: ft(40), years: 15, growth: 'fast', bloom: { season: 'Late spring', color: 'Lavender blue' }, foliage: 'foliage-light', bark: 'bark-gray', flower: 'flower-purple', description: 'A spreading subtropical tree with fern-like leaves, covered in clouds of lavender-blue flowers in late spring.' },
    { id: 'kousa-dogwood', name: 'Kousa Dogwood', botanical: 'Cornus kousa', type: 'deciduous-tree', form: 'spreading', evergreen: false, zones: [5, 8], sun: ['full', 'part'], water: 'medium', height: ft(25), spread: ft(25), start: { height: ft(5), spread: ft(2.5) }, years: 15, growth: 'slow', bloom: { season: 'Late spring', color: 'White' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Red-purple', description: 'A disease-resistant dogwood with pointed white bracts after the leaves emerge, raspberry-like fruit and mottled bark.' },
    // Evergreen trees
    { id: 'live-oak', name: 'Southern Live Oak', botanical: 'Quercus virginiana', type: 'evergreen-tree', form: 'spreading', evergreen: true, zones: [8, 10], sun: ['full'], water: 'medium', height: ft(50), spread: ft(70), years: 40, growth: 'medium', foliage: 'foliage-dark', bark: 'bark-gray', traits: ['native', 'salt tolerant'], description: 'The iconic southern oak: a massive, wide-spreading evergreen crown on sweeping limbs.' },
    { id: 'olive', name: 'Olive', botanical: 'Olea europaea', type: 'evergreen-tree', form: 'round', evergreen: true, zones: [8, 11], sun: ['full'], water: 'low', height: ft(25), spread: ft(25), start: { height: ft(6), spread: ft(3) }, years: 20, growth: 'slow', foliage: 'foliage-blue', bark: 'bark-gray', traits: ['drought tolerant'], description: 'A Mediterranean tree with silvery gray-green leaves and gnarled trunks; superb in dry, sunny gardens.' },
    { id: 'norway-spruce', name: 'Norway Spruce', botanical: 'Picea abies', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [2, 7], sun: ['full'], water: 'medium', height: ft(60), spread: ft(30), years: 30, growth: 'fast', foliage: 'foliage-dark', bark: 'bark-brown', description: 'A fast, tall pyramidal spruce with drooping branchlets; widely used for windbreaks and screens.' },
    { id: 'douglas-fir', name: 'Douglas Fir', botanical: 'Pseudotsuga menziesii', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [4, 6], sun: ['full'], water: 'medium', height: ft(70), spread: ft(25), years: 30, growth: 'medium', foliage: 'foliage-green', bark: 'bark-brown', traits: ['native'], description: 'The great conifer of the West: soft, fragrant needles on a dense, symmetrical pyramid.' },
    { id: 'ponderosa-pine', name: 'Ponderosa Pine', botanical: 'Pinus ponderosa', type: 'evergreen-tree', form: 'pine', evergreen: true, zones: [3, 7], sun: ['full'], water: 'low', height: ft(70), spread: ft(30), years: 40, growth: 'medium', foliage: 'foliage-green', bark: 'bark-brown', traits: ['native', 'drought tolerant'], description: 'A drought-hardy western pine with long needles and cinnamon-colored, puzzle-plate bark.' },
    { id: 'coast-redwood', name: 'Coast Redwood', botanical: 'Sequoia sempervirens', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [7, 9], sun: ['full', 'part'], water: 'high', height: ft(90), spread: ft(25), years: 30, growth: 'fast', foliage: 'foliage-dark', bark: 'bark-brown', traits: ['native'], description: 'A fast, stately conifer with soft flat needles and fibrous red-brown bark; needs room and water.' },
    { id: 'hemlock', name: 'Eastern Hemlock', botanical: 'Tsuga canadensis', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [3, 7], sun: ['part', 'shade'], water: 'high', height: ft(50), spread: ft(25), years: 30, growth: 'medium', foliage: 'foliage-dark', bark: 'bark-brown', traits: ['native', 'shade tolerant'], description: 'A graceful, shade-tolerant native conifer with fine needles and gently drooping branch tips.' },
    { id: 'leyland-cypress', name: 'Leyland Cypress', botanical: '× Cuprocyparis leylandii', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [6, 10], sun: ['full'], water: 'medium', height: ft(50), spread: ft(15), start: { height: ft(5), spread: ft(2) }, years: 15, growth: 'fast', foliage: 'foliage-green', bark: 'bark-brown', description: 'A very fast, dense, narrow-pyramidal evergreen, widely planted for quick privacy screens.' },
    { id: 'italian-cypress', name: 'Italian Cypress', botanical: 'Cupressus sempervirens', type: 'evergreen-tree', form: 'columnar', evergreen: true, zones: [7, 10], sun: ['full'], water: 'low', height: ft(40), spread: ft(5), start: { height: ft(6), spread: ft(1.5) }, years: 20, growth: 'fast', foliage: 'foliage-dark', bark: 'bark-brown', traits: ['drought tolerant'], description: 'A pencil-thin Mediterranean column of dark green foliage, used as a formal vertical accent.' },
    { id: 'american-holly', name: 'American Holly', botanical: 'Ilex opaca', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [5, 9], sun: ['full', 'part'], water: 'medium', height: ft(30), spread: ft(15), years: 25, growth: 'slow', foliage: 'foliage-dark', bark: 'bark-gray', traits: ['native', 'attracts birds'], description: 'A native broadleaf evergreen with spiny leaves and red winter berries on female plants.' },
    { id: 'red-cedar', name: 'Eastern Red Cedar', botanical: 'Juniperus virginiana', type: 'evergreen-tree', form: 'columnar', evergreen: true, zones: [2, 9], sun: ['full'], water: 'low', height: ft(40), spread: ft(12), years: 30, growth: 'medium', foliage: 'foliage-dark', bark: 'bark-brown', traits: ['native', 'drought tolerant', 'deer resistant'], description: 'A tough, narrow native juniper that grows almost anywhere; blue berries feed winter birds.' },
    { id: 'deodar-cedar', name: 'Deodar Cedar', botanical: 'Cedrus deodara', type: 'evergreen-tree', form: 'conical', evergreen: true, zones: [7, 9], sun: ['full'], water: 'medium', height: ft(50), spread: ft(30), years: 30, growth: 'medium', foliage: 'foliage-blue', bark: 'bark-gray', description: 'A graceful, broad pyramidal cedar with soft blue-green needles and nodding branch tips.' },
    // Palms
    { id: 'windmill-palm', name: 'Windmill Palm', botanical: 'Trachycarpus fortunei', type: 'palm', form: 'palm-fan', evergreen: true, zones: [7, 11], sun: ['full', 'part'], water: 'medium', height: ft(20), spread: ft(8), start: { height: ft(4), spread: ft(4) }, years: 15, growth: 'slow', foliage: 'foliage-dark', bark: 'bark-brown', description: 'One of the hardiest palms, with a fibrous trunk and a tidy crown of stiff, rounded fans.' },
    { id: 'canary-date-palm', name: 'Canary Island Date Palm', botanical: 'Phoenix canariensis', type: 'palm', form: 'palm-feather', evergreen: true, zones: [9, 11], sun: ['full'], water: 'medium', height: ft(50), spread: ft(30), start: { height: ft(8), spread: ft(8) }, years: 25, growth: 'slow', foliage: 'foliage-dark', bark: 'bark-brown', description: 'A massive feather palm with a thick trunk and a huge, full crown of arching fronds.' },
    { id: 'california-fan-palm', name: 'California Fan Palm', botanical: 'Washingtonia filifera', type: 'palm', form: 'palm-fan', evergreen: true, zones: [9, 11], sun: ['full'], water: 'low', height: ft(50), spread: ft(15), start: { height: ft(8), spread: ft(6) }, years: 25, growth: 'medium', foliage: 'foliage-green', bark: 'bark-gray', traits: ['native', 'drought tolerant'], description: 'A stout desert fan palm whose dead fronds form a "skirt" on the trunk.' },
    { id: 'sago-palm', name: 'Sago Palm', botanical: 'Cycas revoluta', type: 'palm', form: 'palm-feather', evergreen: true, zones: [8, 11], sun: ['full', 'part'], water: 'low', height: ft(6), spread: ft(6), start: { height: ft(1.5), spread: ft(2) }, years: 20, growth: 'slow', foliage: 'foliage-dark', bark: 'bark-brown', traits: ['drought tolerant'], description: 'A slow, palm-like cycad with stiff, glossy feathery leaves on a short shaggy trunk.' },
    // Shrubs
    { id: 'rhododendron', name: 'Catawba Rhododendron', botanical: 'Rhododendron catawbiense', type: 'shrub', form: 'mound', evergreen: true, zones: [4, 8], sun: ['part', 'shade'], water: 'medium', height: ft(8), spread: ft(8), start: { height: ft(2), spread: ft(2) }, years: 10, growth: 'slow', bloom: { season: 'Late spring', color: 'Purple-pink' }, foliage: 'foliage-dark', flower: 'flower-purple', traits: ['native', 'shade tolerant'], description: 'A large broadleaf evergreen with leathery leaves and big trusses of lilac-purple flowers in late spring.' },
    { id: 'forsythia', name: 'Forsythia', botanical: 'Forsythia × intermedia', type: 'shrub', form: 'upright-shrub', evergreen: false, zones: [5, 8], sun: ['full'], water: 'medium', height: ft(8), spread: ft(10), start: { height: ft(2), spread: ft(2) }, years: 5, growth: 'fast', bloom: { season: 'Early spring', color: 'Yellow' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-yellow', fall: 'Yellow', description: 'A fountain of arching stems covered in bright yellow bells before the leaves in early spring.' },
    { id: 'spirea', name: 'Japanese Spirea', botanical: "Spiraea japonica 'Anthony Waterer'", type: 'shrub', form: 'mound', evergreen: false, zones: [4, 9], sun: ['full', 'part'], water: 'medium', height: ft(3), spread: ft(4), start: { height: ft(1), spread: ft(1) }, years: 4, growth: 'fast', bloom: { season: 'Summer', color: 'Pink' }, foliage: 'foliage-green', flower: 'flower-pink', fall: 'Bronze', traits: ['attracts pollinators', 'deer resistant'], description: 'A tough, compact shrub with flat-topped pink flower clusters through summer.' },
    { id: 'blue-holly', name: 'Blue Holly', botanical: "Ilex × meserveae 'Blue Princess'", type: 'shrub', form: 'mound', evergreen: true, zones: [5, 8], sun: ['full', 'part'], water: 'medium', height: ft(10), spread: ft(8), start: { height: ft(2), spread: ft(2) }, years: 12, growth: 'slow', foliage: 'foliage-dark', traits: ['deer resistant', 'attracts birds'], description: 'A dense, glossy blue-green holly with bright red winter berries; a classic foundation and hedge shrub.' },
    { id: 'yew', name: 'Spreading Yew', botanical: "Taxus × media 'Densiformis'", type: 'shrub', form: 'mound', evergreen: true, zones: [4, 7], sun: ['full', 'part', 'shade'], water: 'medium', height: ft(4), spread: ft(6), start: { height: ft(1.5), spread: ft(1.5) }, years: 10, growth: 'slow', foliage: 'foliage-dark', traits: ['shade tolerant'], description: 'A dense, dark green needled evergreen that takes shearing and shade; ideal for hedges.' },
    { id: 'barberry', name: 'Crimson Pygmy Barberry', botanical: "Berberis thunbergii 'Crimson Pygmy'", type: 'shrub', form: 'mound', evergreen: false, zones: [4, 8], sun: ['full'], water: 'low', height: ft(2), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 5, growth: 'slow', foliage: 'foliage-red', fall: 'Scarlet', traits: ['deer resistant', 'drought tolerant'], description: 'A compact mound of small burgundy-red leaves on thorny stems, scarlet in fall.' },
    { id: 'viburnum', name: 'Doublefile Viburnum', botanical: 'Viburnum plicatum f. tomentosum', type: 'shrub', form: 'upright-shrub', evergreen: false, zones: [5, 8], sun: ['full', 'part'], water: 'medium', height: ft(10), spread: ft(12), start: { height: ft(2), spread: ft(2) }, years: 10, growth: 'medium', bloom: { season: 'Spring', color: 'White' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Red-purple', traits: ['attracts birds'], description: 'A layered shrub with rows of flat white flower clusters along horizontal branches in spring.' },
    { id: 'butterfly-bush', name: 'Butterfly Bush', botanical: "Buddleja davidii 'Black Knight'", type: 'shrub', form: 'upright-shrub', evergreen: false, zones: [5, 9], sun: ['full'], water: 'low', height: ft(6), spread: ft(5), start: { height: ft(1.5), spread: ft(1.5) }, years: 3, growth: 'fast', bloom: { season: 'Summer', color: 'Purple' }, foliage: 'foliage-blue', bark: 'bark-gray', flower: 'flower-purple', traits: ['attracts pollinators', 'fragrant', 'drought tolerant'], description: 'An airy shrub with long, fragrant purple flower spikes that draw butterflies all summer.' },
    { id: 'burning-bush', name: 'Dwarf Burning Bush', botanical: "Euonymus alatus 'Compactus'", type: 'shrub', form: 'mound', evergreen: false, zones: [4, 8], sun: ['full', 'part'], water: 'medium', height: ft(8), spread: ft(8), start: { height: ft(2), spread: ft(2) }, years: 10, growth: 'medium', foliage: 'foliage-green', fall: 'Scarlet', description: 'A dense, rounded shrub famous for its blazing scarlet fall color.' },
    { id: 'oleander', name: 'Oleander', botanical: 'Nerium oleander', type: 'shrub', form: 'upright-shrub', evergreen: true, zones: [8, 11], sun: ['full'], water: 'low', height: ft(10), spread: ft(10), start: { height: ft(2), spread: ft(2) }, years: 6, growth: 'fast', bloom: { season: 'Summer', color: 'Pink' }, foliage: 'foliage-dark', bark: 'bark-gray', flower: 'flower-pink', traits: ['drought tolerant', 'salt tolerant', 'deer resistant'], description: 'A tough, heat-loving evergreen with narrow leaves and clusters of pink flowers all summer (all parts are toxic).' },
    { id: 'rosemary', name: 'Rosemary', botanical: 'Salvia rosmarinus', type: 'shrub', form: 'mound', evergreen: true, zones: [7, 10], sun: ['full'], water: 'low', height: ft(4), spread: ft(4), start: { height: ft(1), spread: ft(1) }, years: 4, growth: 'medium', bloom: { season: 'Winter to spring', color: 'Blue' }, foliage: 'foliage-blue', flower: 'flower-blue', traits: ['drought tolerant', 'fragrant', 'deer resistant', 'attracts pollinators'], description: 'An aromatic Mediterranean herb shrub with needle-like gray-green leaves and small blue flowers.' },
    { id: 'camellia', name: 'Camellia', botanical: 'Camellia japonica', type: 'shrub', form: 'upright-shrub', evergreen: true, zones: [7, 9], sun: ['part', 'shade'], water: 'medium', height: ft(10), spread: ft(8), start: { height: ft(2), spread: ft(1.5) }, years: 15, growth: 'slow', bloom: { season: 'Winter', color: 'Red' }, foliage: 'foliage-dark', bark: 'bark-gray', flower: 'flower-red', traits: ['shade tolerant'], description: 'A glossy broadleaf evergreen with rose-like red, pink or white flowers in winter and early spring.' },
    { id: 'gardenia', name: 'Gardenia', botanical: 'Gardenia jasminoides', type: 'shrub', form: 'mound', evergreen: true, zones: [8, 11], sun: ['part'], water: 'medium', height: ft(5), spread: ft(5), start: { height: ft(1), spread: ft(1) }, years: 6, growth: 'medium', bloom: { season: 'Summer', color: 'White' }, foliage: 'foliage-dark', flower: 'flower-white', traits: ['fragrant'], description: 'A dense evergreen with glossy leaves and intensely fragrant creamy-white summer flowers.' },
    { id: 'alberta-spruce', name: 'Dwarf Alberta Spruce', botanical: "Picea glauca 'Conica'", type: 'shrub', form: 'conical', evergreen: true, zones: [3, 6], sun: ['full', 'part'], water: 'medium', height: ft(10), spread: ft(5), start: { height: ft(2), spread: ft(1) }, years: 20, growth: 'slow', foliage: 'foliage-green', bark: 'bark-brown', description: 'A neat, slow-growing cone of soft, dense needles; popular in containers and formal plantings.' },
    { id: 'panicle-hydrangea', name: 'Limelight Hydrangea', botanical: "Hydrangea paniculata 'Limelight'", type: 'shrub', form: 'upright-shrub', evergreen: false, zones: [3, 8], sun: ['full', 'part'], water: 'medium', height: ft(7), spread: ft(7), start: { height: ft(2), spread: ft(2) }, years: 4, growth: 'fast', bloom: { season: 'Summer to fall', color: 'Lime white' }, foliage: 'foliage-green', bark: 'bark-gray', flower: 'flower-white', fall: 'Yellow', traits: ['attracts pollinators'], description: 'A hardy, sun-tolerant hydrangea with huge lime-to-white flower cones that age to pink in fall.' },
    // Perennials
    { id: 'black-eyed-susan', name: 'Black-Eyed Susan', botanical: "Rudbeckia fulgida 'Goldsturm'", type: 'perennial', form: 'clump-flower', evergreen: false, zones: [3, 9], sun: ['full', 'part'], water: 'medium', height: ft(2), spread: ft(2), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'fast', bloom: { season: 'Summer to fall', color: 'Golden yellow' }, foliage: 'foliage-dark', flower: 'flower-yellow', traits: ['native', 'attracts pollinators', 'deer resistant'], description: 'A long-blooming native with golden daisies and dark cones from midsummer into fall.' },
    { id: 'salvia', name: 'Meadow Sage', botanical: "Salvia nemorosa 'May Night'", type: 'perennial', form: 'spiky', evergreen: false, zones: [4, 8], sun: ['full'], water: 'low', height: ft(1.5), spread: ft(1.5), start: { height: ft(0.5), spread: ft(0.5) }, years: 2, growth: 'medium', bloom: { season: 'Late spring', color: 'Violet blue' }, foliage: 'foliage-green', flower: 'flower-purple', traits: ['attracts pollinators', 'deer resistant', 'drought tolerant'], description: 'Dense spikes of deep violet-blue flowers over aromatic leaves; reblooms when deadheaded.' },
    { id: 'sedum', name: 'Autumn Joy Sedum', botanical: "Hylotelephium 'Herbstfreude'", type: 'perennial', form: 'clump-flower', evergreen: false, zones: [3, 9], sun: ['full'], water: 'low', height: ft(2), spread: ft(2), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'medium', bloom: { season: 'Late summer to fall', color: 'Rosy pink' }, foliage: 'foliage-blue', flower: 'flower-pink', traits: ['drought tolerant', 'attracts pollinators'], description: 'Succulent blue-green leaves under broad flower heads that open pink and age to rusty red.' },
    { id: 'peony', name: 'Garden Peony', botanical: 'Paeonia lactiflora', type: 'perennial', form: 'clump-flower', evergreen: false, zones: [3, 8], sun: ['full'], water: 'medium', height: ft(3), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 3, growth: 'slow', bloom: { season: 'Late spring', color: 'Pink' }, foliage: 'foliage-green', flower: 'flower-pink', traits: ['fragrant', 'deer resistant'], description: 'A long-lived perennial with huge, fragrant double flowers in late spring and handsome foliage.' },
    { id: 'bearded-iris', name: 'Bearded Iris', botanical: 'Iris germanica', type: 'perennial', form: 'strappy', evergreen: false, zones: [3, 9], sun: ['full'], water: 'low', height: ft(3), spread: ft(2), start: { height: ft(1), spread: ft(0.75) }, years: 2, growth: 'medium', bloom: { season: 'Late spring', color: 'Purple' }, foliage: 'foliage-blue', flower: 'flower-purple', traits: ['deer resistant', 'drought tolerant'], description: 'Sword-shaped blue-green leaves and ruffled, bearded flowers in late spring.' },
    { id: 'coreopsis', name: 'Threadleaf Coreopsis', botanical: "Coreopsis verticillata 'Moonbeam'", type: 'perennial', form: 'clump-flower', evergreen: false, zones: [3, 9], sun: ['full'], water: 'low', height: ft(2), spread: ft(2), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'fast', bloom: { season: 'Summer', color: 'Pale yellow' }, foliage: 'foliage-light', flower: 'flower-yellow', traits: ['native', 'drought tolerant', 'attracts pollinators'], description: 'Airy, needle-fine foliage covered in soft butter-yellow daisies all summer.' },
    { id: 'catmint', name: 'Catmint', botanical: "Nepeta × faassenii 'Walker's Low'", type: 'perennial', form: 'spiky', evergreen: false, zones: [3, 8], sun: ['full'], water: 'low', height: ft(2), spread: ft(3), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'fast', bloom: { season: 'Spring to fall', color: 'Lavender blue' }, foliage: 'foliage-blue', flower: 'flower-blue', traits: ['deer resistant', 'drought tolerant', 'attracts pollinators', 'fragrant'], description: 'A billowing mound of aromatic gray-green leaves and lavender-blue flowers from spring to fall.' },
    { id: 'russian-sage', name: 'Russian Sage', botanical: 'Salvia yangii', type: 'perennial', form: 'spiky', evergreen: false, zones: [4, 9], sun: ['full'], water: 'low', height: ft(4), spread: ft(3), start: { height: ft(1), spread: ft(1) }, years: 2, growth: 'fast', bloom: { season: 'Summer to fall', color: 'Lavender' }, foliage: 'foliage-blue', flower: 'flower-purple', traits: ['drought tolerant', 'deer resistant', 'attracts pollinators'], description: 'Silvery stems and a haze of tiny lavender flowers from midsummer to fall; loves heat.' },
    { id: 'astilbe', name: 'Astilbe', botanical: 'Astilbe × arendsii', type: 'perennial', form: 'clump-flower', evergreen: false, zones: [4, 8], sun: ['part', 'shade'], water: 'high', height: ft(2), spread: ft(2), start: { height: ft(0.5), spread: ft(0.75) }, years: 2, growth: 'medium', bloom: { season: 'Summer', color: 'Pink' }, foliage: 'foliage-dark', flower: 'flower-pink', traits: ['shade tolerant', 'deer resistant'], description: 'Feathery plumes of pink flowers over fern-like leaves; brightens moist, shady beds.' },
    { id: 'coral-bells', name: 'Coral Bells', botanical: "Heuchera 'Palace Purple'", type: 'perennial', form: 'hosta', evergreen: true, zones: [4, 9], sun: ['part', 'shade'], water: 'medium', height: ft(1.5), spread: ft(1.5), start: { height: ft(0.5), spread: ft(0.5) }, years: 2, growth: 'medium', bloom: { season: 'Early summer', color: 'White' }, foliage: 'foliage-red', flower: 'flower-white', traits: ['native', 'shade tolerant'], description: 'Mounds of maple-shaped, deep purple leaves with airy wands of tiny white flowers.' },
    { id: 'shasta-daisy', name: 'Shasta Daisy', botanical: "Leucanthemum × superbum 'Becky'", type: 'perennial', form: 'clump-flower', evergreen: false, zones: [5, 9], sun: ['full'], water: 'medium', height: ft(3), spread: ft(2), start: { height: ft(0.75), spread: ft(0.75) }, years: 2, growth: 'fast', bloom: { season: 'Summer', color: 'White' }, foliage: 'foliage-dark', flower: 'flower-white', traits: ['attracts pollinators'], description: 'Classic white daisies with golden centers on sturdy stems all summer.' },
    // Grasses
    { id: 'maiden-grass', name: 'Maiden Grass', botanical: "Miscanthus sinensis 'Gracillimus'", type: 'grass', form: 'grass', evergreen: false, zones: [5, 9], sun: ['full'], water: 'medium', height: ft(6), spread: ft(4), start: { height: ft(1.5), spread: ft(1) }, years: 3, growth: 'fast', bloom: { season: 'Late summer', color: 'Silvery pink' }, foliage: 'foliage-light', flower: 'grass-plume', fall: 'Straw', traits: ['deer resistant'], description: 'A tall, graceful fountain of fine, silver-ribbed leaves with feathery plumes in late summer.' },
    { id: 'blue-fescue', name: 'Blue Fescue', botanical: "Festuca glauca 'Elijah Blue'", type: 'grass', form: 'grass', evergreen: true, zones: [4, 8], sun: ['full'], water: 'low', height: ft(1), spread: ft(1), start: { height: ft(0.4), spread: ft(0.4) }, years: 2, growth: 'medium', foliage: 'foliage-blue', traits: ['drought tolerant', 'deer resistant'], description: 'Neat, tufted mounds of fine, powder-blue leaves for edging and rock gardens.' },
    { id: 'little-bluestem', name: 'Little Bluestem', botanical: "Schizachyrium scoparium 'The Blues'", type: 'grass', form: 'grass', evergreen: false, zones: [3, 9], sun: ['full'], water: 'low', height: ft(3), spread: ft(2), start: { height: ft(1), spread: ft(0.75) }, years: 2, growth: 'medium', foliage: 'foliage-blue', fall: 'Copper orange', traits: ['native', 'drought tolerant'], description: 'An upright native prairie grass with blue summer foliage that turns copper-orange in fall.' },
    // Groundcover
    { id: 'periwinkle', name: 'Periwinkle', botanical: 'Vinca minor', type: 'groundcover', form: 'mat', evergreen: true, zones: [4, 8], sun: ['part', 'shade'], water: 'medium', height: 6, spread: ft(2), start: { height: 2, spread: 6 }, years: 2, growth: 'fast', bloom: { season: 'Spring', color: 'Blue' }, foliage: 'foliage-dark', flower: 'flower-blue', traits: ['shade tolerant', 'deer resistant'], description: 'A glossy evergreen carpet for shade with periwinkle-blue spring flowers.' },
    { id: 'english-ivy', name: 'English Ivy', botanical: 'Hedera helix', type: 'groundcover', form: 'mat', evergreen: true, zones: [5, 11], sun: ['part', 'shade'], water: 'medium', height: 8, spread: ft(3), start: { height: 3, spread: ft(1) }, years: 3, growth: 'fast', foliage: 'foliage-dark', traits: ['shade tolerant'], description: 'A vigorous evergreen vine used as a groundcover in deep shade; keep it off trees and walls.' },
    { id: 'creeping-thyme', name: 'Creeping Thyme', botanical: 'Thymus serpyllum', type: 'groundcover', form: 'mat', evergreen: true, zones: [4, 9], sun: ['full'], water: 'low', height: 3, spread: ft(1.5), start: { height: 1, spread: 6 }, years: 2, growth: 'medium', bloom: { season: 'Summer', color: 'Purple' }, foliage: 'foliage-green', flower: 'flower-purple', traits: ['drought tolerant', 'fragrant', 'attracts pollinators'], description: 'A fragrant, walkable mat of tiny leaves covered in purple summer flowers; good between pavers.' },
    { id: 'liriope', name: 'Lilyturf', botanical: "Liriope muscari 'Big Blue'", type: 'groundcover', form: 'strappy', evergreen: true, zones: [5, 10], sun: ['part', 'shade', 'full'], water: 'medium', height: ft(1), spread: ft(1.5), start: { height: 4, spread: 6 }, years: 2, growth: 'medium', bloom: { season: 'Late summer', color: 'Lavender' }, foliage: 'foliage-dark', flower: 'flower-purple', traits: ['deer resistant', 'shade tolerant'], description: 'Grassy evergreen clumps with spikes of lavender flowers in late summer; a tidy edging plant.' },
    { id: 'sweet-woodruff', name: 'Sweet Woodruff', botanical: 'Galium odoratum', type: 'groundcover', form: 'mat', evergreen: false, zones: [4, 8], sun: ['shade', 'part'], water: 'medium', height: 8, spread: ft(1.5), start: { height: 3, spread: 6 }, years: 2, growth: 'fast', bloom: { season: 'Spring', color: 'White' }, foliage: 'foliage-light', flower: 'flower-white', traits: ['shade tolerant', 'fragrant', 'deer resistant'], description: 'Whorls of bright green leaves and starry white spring flowers; fragrant when dried.' },
  ];
  return rows.map((r) => {
    const start = r.start ?? (r.type === 'deciduous-tree' || r.type === 'evergreen-tree' ? { height: Math.min(r.height, ft(7)), spread: Math.min(r.spread, ft(3)) } : { height: r.height * 0.35, spread: r.spread * 0.35 });
    return { ...r, category: cat[r.type], start };
  });
}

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

// ---------------------------------------------------------------------------
// Plant Chooser attributes (derived)

export const LEAF_COLORS = ['Green', 'Dark green', 'Light green', 'Blue-green', 'Red/purple'] as const;
export type LeafColor = (typeof LEAF_COLORS)[number];

export function leafColor(sp: Species): LeafColor {
  switch (sp.foliage) {
    case 'foliage-dark':
      return 'Dark green';
    case 'foliage-light':
      return 'Light green';
    case 'foliage-blue':
      return 'Blue-green';
    case 'foliage-red':
      return 'Red/purple';
    default:
      return 'Green';
  }
}

export const FLOWER_COLORS = ['White', 'Pink', 'Red', 'Purple', 'Blue', 'Yellow', 'Orange'] as const;
export type FlowerColor = (typeof FLOWER_COLORS)[number];

/** The flower colours a species shows (from its bloom description). */
export function flowerColors(sp: Species): FlowerColor[] {
  if (!sp.bloom) return [];
  const c = sp.bloom.color.toLowerCase();
  const out = new Set<FlowerColor>();
  if (/white|cream|lime/.test(c)) out.add('White');
  if (/pink|rose|watermelon/.test(c)) out.add('Pink');
  if (/red|watermelon/.test(c)) out.add('Red');
  if (/purple|lilac|violet|lavender|plum/.test(c)) out.add('Purple');
  if (/blue|lavender/.test(c)) out.add('Blue');
  if (/yellow|gold|wheat|straw/.test(c)) out.add('Yellow');
  if (/orange|copper/.test(c)) out.add('Orange');
  if (!out.size) out.add(sp.flower === 'flower-white' ? 'White' : 'Pink');
  return [...out];
}

export const BLOOM_TIMES = ['Winter', 'Spring', 'Summer', 'Fall'] as const;
export type BloomTime = (typeof BLOOM_TIMES)[number];

/** Seasons a species blooms in ("Spring to frost" → spring, summer, fall). */
export function bloomTimes(sp: Species): BloomTime[] {
  if (!sp.bloom) return [];
  const s = sp.bloom.season.toLowerCase();
  const idx = (w: string): number => (/winter/.test(w) ? 0 : /spring/.test(w) ? 1 : /summer/.test(w) ? 2 : /fall|autumn|frost/.test(w) ? 3 : -1);
  const parts = s.split(/\s+to\s+|\s+and\s+/);
  const a = idx(parts[0]);
  const b = parts.length > 1 ? idx(parts[parts.length - 1]) : a;
  if (a < 0) return [];
  const out: BloomTime[] = [];
  if (/\bto\b/.test(s) && b >= 0) {
    for (let k = a; ; k = (k + 1) % 4) {
      out.push(BLOOM_TIMES[k]);
      if (k === b || out.length === 4) break;
    }
  } else {
    out.push(BLOOM_TIMES[a]);
    if (b >= 0 && b !== a) out.push(BLOOM_TIMES[b]);
  }
  return out;
}

export const TRAITS = ['native', 'drought tolerant', 'deer resistant', 'attracts pollinators', 'attracts birds', 'fragrant', 'shade tolerant', 'salt tolerant', 'urban tolerant'] as const;

/** Special characteristics, including those implied by the data. */
export function traitsOf(sp: Species): string[] {
  const t = new Set(sp.traits ?? []);
  if (sp.water === 'low') t.add('drought tolerant');
  if (sp.sun.includes('shade')) t.add('shade tolerant');
  return [...t];
}

/** The material for a deciduous plant's fall foliage (or a dormant grass), from its fall colour. */
export function fallMaterial(sp: Species): string {
  const f = (sp.fall ?? '').toLowerCase();
  if (sp.type === 'grass' || sp.type === 'perennial') return /copper|orange/.test(f) ? 'foliage-orange' : 'foliage-dormant';
  if (/scarlet|brilliant red|wine|red-purple|crimson/.test(f)) return 'foliage-scarlet';
  if (/orange|rusty|copper/.test(f)) return 'foliage-orange';
  if (/russet|bronze/.test(f)) return 'foliage-bronze';
  if (/red/.test(f)) return 'foliage-autumn';
  return 'foliage-yellow';
}

/** USDA hardiness zones: average annual extreme minimum temperature (°F). */
export const HARDINESS_ZONES: { zone: number; minF: number; maxF: number }[] = [
  { zone: 1, minF: -60, maxF: -50 },
  { zone: 2, minF: -50, maxF: -40 },
  { zone: 3, minF: -40, maxF: -30 },
  { zone: 4, minF: -30, maxF: -20 },
  { zone: 5, minF: -20, maxF: -10 },
  { zone: 6, minF: -10, maxF: 0 },
  { zone: 7, minF: 0, maxF: 10 },
  { zone: 8, minF: 10, maxF: 20 },
  { zone: 9, minF: 20, maxF: 30 },
  { zone: 10, minF: 30, maxF: 40 },
  { zone: 11, minF: 40, maxF: 50 },
  { zone: 12, minF: 50, maxF: 60 },
  { zone: 13, minF: 60, maxF: 70 },
];
