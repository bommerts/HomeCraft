# Canonical material ids

Reference these ids from features. Core registers: default, paint-white, paint-ceiling, trim-white,
window-frame-white, door-wood, metal-brushed, glass-clear, floor-oak, concrete, ground-grass.
The Materials feature registers rich versions (procedural textures) of ALL ids below inside its init().
If your feature uses a non-core id, ALSO register a simple fallback definition (color + roughness) with
registerMaterial at module load so your feature looks right on its own; the Materials feature replaces it.

Paint: paint-white, paint-ceiling, paint-cream, paint-greige, paint-gray, paint-charcoal, paint-black, paint-navy,
  paint-blue, paint-sage, paint-green, paint-red, paint-yellow, paint-terracotta
Trim & frames: trim-white, trim-wood, door-wood, door-white, door-black, window-frame-white, window-frame-black,
  window-frame-bronze
Glass: glass-clear, glass-frosted, glass-tinted, mirror
Wood floors: floor-oak, floor-maple, floor-walnut, floor-hickory, floor-gray-wash, floor-herringbone
Tile: tile-white-12, tile-gray-24, tile-beige-18, tile-subway-white, tile-hex-white, tile-slate, tile-terracotta,
  tile-marble, tile-checker
Carpet & resilient: carpet-beige, carpet-gray, carpet-blue, vinyl-plank-gray, laminate-oak
Stone: stone-granite-black, stone-granite-white, stone-marble-white, stone-travertine, stone-fieldstone,
  stone-ledgestone, stone-slate
Countertops: counter-quartz-white, counter-quartz-gray, counter-granite-black, counter-granite-brown,
  counter-marble, counter-butcher-block, counter-laminate, counter-concrete, counter-soapstone
Cabinets: cabinet-white, cabinet-gray, cabinet-navy, cabinet-green, cabinet-maple, cabinet-cherry,
  cabinet-walnut, cabinet-espresso
Siding: siding-lap-white, siding-lap-gray, siding-lap-blue, siding-lap-sage, siding-lap-tan, siding-vinyl-white,
  siding-shake-cedar, siding-board-batten-white, siding-board-batten-black, siding-fiber-cement-gray,
  stucco-white, stucco-tan, log-pine
Masonry: brick-red, brick-brown, brick-white, brick-painted-white, block-concrete
Roofing: roof-shingle-charcoal, roof-shingle-weathered, roof-shingle-brown, roof-shingle-black,
  roof-metal-black, roof-metal-red, roof-metal-galvalume, roof-metal-green, roof-tile-clay, roof-slate,
  roof-shake-cedar, roof-membrane-white, roof-membrane-black, roof-gravel
Ground & paving: concrete, concrete-broom, concrete-stamped, asphalt, pavers-brick, pavers-gray, flagstone,
  gravel, mulch, dirt, sand, ground-grass, water
Metals: metal-brushed, metal-stainless, metal-chrome, metal-black, metal-bronze, metal-brass, metal-copper,
  metal-galvanized, metal-aluminum, metal-iron
Wood & lumber: wood-oak, wood-maple, wood-cherry, wood-walnut, wood-pine, wood-cedar, wood-teak, wood-white-oak,
  lumber-spf, lumber-treated, plywood, osb, decking-composite-brown, decking-composite-gray, decking-cedar
Building: drywall, insulation, house-wrap
Fabric & leather: fabric-white, fabric-linen, fabric-gray, fabric-charcoal, fabric-beige, fabric-navy,
  fabric-blue, fabric-green, fabric-red, fabric-mustard, velvet-green, velvet-blue, leather-brown,
  leather-black, leather-cognac, leather-white
Plastic & ceramic: plastic-white, plastic-black, porcelain-white, ceramic-white, rubber-black
Nature: foliage-green, foliage-dark, foliage-autumn, foliage-flowering, bark-brown, bark-gray
Light: light-bulb (emissive warm white), light-diffuser (emissive soft)
