// Which IFC4 class (and PredefinedType) a library object is exported as:
// outlets, switches, light fixtures, sanitary terminals, appliances, HVAC
// equipment, columns and furniture get their proper classes instead of
// IfcFurnishingElement, so BIM viewers and quantity tools sort them right.
// Plants are IfcGeographicElements on the site. Pure: no plan or DOM.

export interface IfcClass {
  /** Upper-case IFC entity name. */
  entity: string;
  /** PredefinedType enumeration value, or null for classes without one (IfcFurnishingElement). */
  predefined: string | null;
}

/** IFC4 classes with the 9-attribute IfcElement layout ending in PredefinedType. */
export const TYPED_OBJECT_CLASSES = [
  'IFCOUTLET',
  'IFCSWITCHINGDEVICE',
  'IFCLIGHTFIXTURE',
  'IFCSANITARYTERMINAL',
  'IFCELECTRICAPPLIANCE',
  'IFCUNITARYEQUIPMENT',
  'IFCAIRTERMINAL',
  'IFCSPACEHEATER',
  'IFCBOILER',
  'IFCFAN',
  'IFCPUMP',
  'IFCTANK',
  'IFCVALVE',
  'IFCWASTETERMINAL',
  'IFCSENSOR',
  'IFCALARM',
  'IFCUNITARYCONTROLELEMENT',
  'IFCELECTRICDISTRIBUTIONBOARD',
  'IFCFLOWMETER',
  'IFCAUDIOVISUALAPPLIANCE',
  'IFCAIRTOAIRHEATRECOVERY',
  'IFCFURNITURE',
  'IFCCOLUMN',
  'IFCBUILDINGELEMENTPROXY',
  'IFCGEOGRAPHICELEMENT',
] as const;

const C = (entity: string, predefined: string | null = 'NOTDEFINED'): IfcClass => ({ entity, predefined });

type Rule = [RegExp, IfcClass | ((name: string) => IfcClass)];

/** Furniture types by name (IfcFurnitureTypeEnum). */
function furniture(name: string): IfcClass {
  if (/\bbed\b|crib|bunk/.test(name)) return C('IFCFURNITURE', 'BED');
  if (/sofa|loveseat|sectional|couch|futon/.test(name)) return C('IFCFURNITURE', 'SOFA');
  if (/desk/.test(name)) return C('IFCFURNITURE', 'DESK');
  if (/chair|stool|bench|recliner|ottoman/.test(name)) return C('IFCFURNITURE', 'CHAIR');
  if (/table|dining set|bistro/.test(name)) return C('IFCFURNITURE', 'TABLE');
  if (/shel|bookcase|rod\b/.test(name)) return C('IFCFURNITURE', 'SHELF');
  if (/file cabinet|filing/.test(name)) return C('IFCFURNITURE', 'FILECABINET');
  return C('IFCFURNITURE');
}

/** Rules by category path (lower case), then name. First match wins. */
const RULES: Rule[] = [
  [/^plants\b/, C('IFCGEOGRAPHICELEMENT', 'NOTDEFINED')],
  [
    /^electrical\/outlets/,
    (n) =>
      C(
        'IFCOUTLET',
        /data|cat ?\d|ethernet|network/.test(n) ? 'DATAOUTLET' : /phone|telephone/.test(n) ? 'TELEPHONEOUTLET' : /tv|coax|cable|audio|video/.test(n) ? 'AUDIOVISUALOUTLET' : 'POWEROUTLET',
      ),
  ],
  [/^electrical\/switches/, (n) => C('IFCSWITCHINGDEVICE', /dimmer/.test(n) ? 'DIMMERSWITCH' : 'TOGGLESWITCH')],
  [
    /^electrical\/devices/,
    (n) =>
      /smoke/.test(n)
        ? C('IFCSENSOR', 'SMOKESENSOR')
        : /\bco\b|carbon monoxide/.test(n)
          ? C('IFCSENSOR', 'COSENSOR')
          : /doorbell|chime|bell/.test(n)
            ? C('IFCALARM', 'BELL')
            : /thermostat/.test(n)
              ? C('IFCUNITARYCONTROLELEMENT', 'THERMOSTAT')
              : /panel|breaker|load center/.test(n)
                ? C('IFCELECTRICDISTRIBUTIONBOARD', 'DISTRIBUTIONBOARD')
                : /meter/.test(n)
                  ? C('IFCFLOWMETER', 'ENERGYMETER')
                  : /speaker/.test(n)
                    ? C('IFCAUDIOVISUALAPPLIANCE', 'SPEAKER')
                    : /fan/.test(n)
                      ? C('IFCFAN')
                      : C('IFCELECTRICAPPLIANCE'),
  ],
  [/^lighting\b/, (n) => (/ceiling fan|fan with light/.test(n) ? C('IFCFAN') : C('IFCLIGHTFIXTURE', /flood|track|spot/.test(n) ? 'DIRECTIONSOURCE' : 'POINTSOURCE'))],
  [
    /^appliances\b/,
    (n) =>
      C(
        'IFCELECTRICAPPLIANCE',
        /dishwasher/.test(n)
          ? 'DISHWASHER'
          : /refrigerator|fridge|wine|beverage/.test(n)
            ? 'REFRIGERATOR'
            : /freezer/.test(n)
              ? 'FREEZER'
              : /microwave/.test(n)
                ? 'MICROWAVE'
                : /range(?! hood)|cooktop|oven|stove(?! hood)/.test(n)
                  ? 'ELECTRICCOOKER'
                  : /washer/.test(n)
                    ? 'WASHINGMACHINE'
                    : /dryer/.test(n)
                      ? 'TUMBLEDRYER'
                      : 'NOTDEFINED',
      ),
  ],
  [
    /^plumbing\b/,
    (n) =>
      C(
        'IFCSANITARYTERMINAL',
        /toilet|water closet|\bwc\b/.test(n)
          ? 'TOILETPAN'
          : /bidet/.test(n)
            ? 'BIDET'
            : /urinal/.test(n)
              ? 'URINAL'
              : /shower/.test(n)
                ? 'SHOWER'
                : /tub|bath(?!room)/.test(n)
                  ? 'BATH'
                  : /kitchen|bar sink|utility|farmhouse|laundry/.test(n)
                    ? 'SINK'
                    : /sink|basin|lavatory/.test(n)
                      ? 'WASHHANDBASIN'
                      : 'NOTDEFINED',
      ),
  ],
  [
    /^mechanical\/plumbing/,
    (n) =>
      /water heater/.test(n)
        ? C('IFCELECTRICAPPLIANCE', 'FREESTANDINGWATERHEATER')
        : /pressure tank/.test(n)
          ? C('IFCTANK', 'PRESSUREVESSEL')
          : /softener/.test(n)
            ? C('IFCTANK', 'VESSEL')
            : /sump|pump/.test(n)
              ? C('IFCPUMP', 'SUMPPUMP')
              : /floor drain/.test(n)
                ? C('IFCWASTETERMINAL', 'FLOORWASTE')
                : /hose bib|spigot/.test(n)
                  ? C('IFCVALVE', 'DRAWOFFCOCK')
                  : /shut-?off|valve/.test(n)
                    ? C('IFCVALVE', 'ISOLATING')
                    : C('IFCBUILDINGELEMENTPROXY'),
  ],
  [
    /^mechanical\/hvac/,
    (n) =>
      /air handler/.test(n)
        ? C('IFCUNITARYEQUIPMENT', 'AIRHANDLER')
        : /condenser|heat pump|mini-?split/.test(n)
          ? C('IFCUNITARYEQUIPMENT', 'SPLITSYSTEM')
          : /dehumidifier/.test(n)
            ? C('IFCUNITARYEQUIPMENT', 'DEHUMIDIFIER')
            : /furnace/.test(n)
              ? C('IFCUNITARYEQUIPMENT')
              : /boiler/.test(n)
                ? C('IFCBOILER', 'WATER')
                : /baseboard/.test(n)
                  ? C('IFCSPACEHEATER', 'CONVECTOR')
                  : /radiator/.test(n)
                    ? C('IFCSPACEHEATER', 'RADIATOR')
                    : /diffuser/.test(n)
                      ? C('IFCAIRTERMINAL', 'DIFFUSER')
                      : /grille|return/.test(n)
                        ? C('IFCAIRTERMINAL', 'GRILLE')
                        : /register|supply/.test(n)
                          ? C('IFCAIRTERMINAL', 'REGISTER')
                          : /erv|hrv|heat recovery/.test(n)
                            ? C('IFCAIRTOAIRHEATRECOVERY')
                            : C('IFCUNITARYEQUIPMENT'),
  ],
  [/^cabinets\b/, C('IFCFURNITURE')],
  [/^furniture\b|^outdoor\b/, (n) => (/hot tub|spa\b/.test(n) ? C('IFCSANITARYTERMINAL', 'BATH') : furniture(n))],
  [/^structure\/columns/, C('IFCCOLUMN', 'COLUMN')],
  [/^structure\b|^fireplaces\b|^shapes\b/, C('IFCBUILDINGELEMENTPROXY')],
];

/** The IFC class of a library object from its catalog category and name (IfcFurnishingElement when nothing fits). */
export function ifcClassOf(category: string | undefined, name: string | undefined): IfcClass {
  const cat = (category ?? '').toLowerCase();
  const n = (name ?? '').toLowerCase();
  for (const [re, cls] of RULES) if (re.test(cat)) return typeof cls === 'function' ? cls(n) : cls;
  return C('IFCFURNISHINGELEMENT', null);
}

/** Is a catalog category a plant (exported on the site)? */
export const isPlantCategory = (category: string | undefined): boolean => /^plants\b/i.test(category ?? '');
