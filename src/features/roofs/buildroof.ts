// The Build Roof dialog (Build > Roof > Build Roof…, Ctrl+R) as Chief
// Architect X18 lays it out [M p.827-834]: a paneled dialog with ROOF
// (Build, Specifications, Roof Height, Roof Overhang, Options), OPTIONS
// (Eaves, Supply), STRUCTURE, RAFTER TAILS, RIDGE CAPS, GUTTER, FRIEZE,
// SHADOW BOARDS and MATERIALS, plus our Roof Styles presets. The settings
// are also the defaults for manually drawn roof and ceiling planes. OK
// stores them (one undo step) and, with Build Roof Planes checked, rebuilds
// the automatic roof.

import type { App } from '../../core/app';
import type { Field } from '../../core/registry';
import { isDialogOpen } from '../../core/ui/dialog';
import { PaneledDialog, type PanelDef } from '../../core/ui/paneled';
import { formatLength } from '../../core/units';
import { applyRoofStyle, STYLE_OPTIONS, type RoofStyle } from './styles';
import { rebuildNow } from './normalize';
import { pitchField, roofSettings, verticalThickness, type RoofSettings, type RoofSupply } from './types';

/** The dialog's working copy: the plan's roof settings plus the Build checkboxes. */
export interface BuildRoofForm extends RoofSettings {
  build: boolean;
  style: RoofStyle;
}

/** Write a form back into the plan settings (inside a commit). */
export function storeRoofSettings(s: Record<string, unknown>, f: RoofSettings): void {
  s.roofPitch = f.roofPitch;
  s.eaveOverhang = f.eaveOverhang;
  s.gableOverhang = f.gableOverhang;
  s.roofThickness = f.roofThickness;
  s.rafterDepth = f.rafterDepth;
  s.roofFraming = f.roofFraming;
  s.roofMaterial = f.roofMaterial;
  s.fasciaHeight = f.fasciaHeight;
  s.soffit = f.soffit;
  s.gutters = f.gutters;
  s.autoRoof = f.autoRoof;
  s.roofPitchDegrees = f.pitchDegrees;
  s.roofRetainManual = f.retainManual;
  s.roofRetainEdited = f.retainEdited;
  s.roofRaiseOffPlate = f.raiseOffPlate;
  s.roofHeelHeight = f.heelHeight;
  s.roofRaiseLower = f.raiseLower;
  s.roofIgnoreTopFloor = f.ignoreTopFloor;
  s.roofSameHeight = f.sameHeight;
  s.roofSameEaves = f.sameEaves;
  s.roofMinAlcove = f.minAlcove;
  s.roofCut = f.cut;
  s.roofFlushEave = f.flushEave;
  s.roofRidgeCaps = f.ridgeCaps;
  s.roofGutterStyle = f.gutterStyle;
  s.roofRafterTails = f.rafterTails;
  s.roofRafterTailLength = f.rafterTailLength;
  s.roofFrieze = f.frieze;
  s.roofFriezeHeight = f.friezeHeight;
  s.roofShadowBoards = f.shadowBoards;
  s.roofShadowBoardHeight = f.shadowBoardHeight;
  s.roofSupply = { ...f.supply };
  s.roofFasciaMaterial = f.fasciaMaterial;
  s.roofLowSlopeMaterial = f.lowSlopeMaterial;
  s.roofSoffitMaterial = f.soffitMaterial;
  s.roofGutterMaterial = f.gutterMaterial;
  s.roofCeilingMaterial = f.ceilingMaterial;
}

const cb = (label: string, value: boolean, set: (v: boolean) => void): Field => ({ kind: 'checkbox', label, value, set });

/** The panels of the dialog for a form (pure: no DOM). `changed` re-renders after a dependent setting changes. */
export function buildRoofPanels(f: BuildRoofForm, changed: () => void): PanelDef[] {
  const again =
    <T,>(fn: (v: T) => void) =>
    (v: T): void => {
      fn(v);
      changed();
    };
  const vsd = verticalThickness(f.roofThickness, f.roofPitch);
  const trusses = f.roofFraming === 'trusses';
  const supply = (k: keyof RoofSupply, label: string): Field => cb(label, f.supply[k], (v) => (f.supply[k] = v));
  const roof: PanelDef = {
    name: 'Roof',
    groups: [
      {
        title: 'Build',
        fields: [
          cb('Build Roof Planes', f.build, again((v) => (f.build = v))),
          cb('Auto Rebuild Roofs', f.autoRoof, (v) => (f.autoRoof = v)),
          cb('Retain Manually Drawn Roof Planes', f.retainManual, (v) => (f.retainManual = v)),
          cb('Retain Edited Automatic Roof Planes', f.retainEdited, (v) => (f.retainEdited = v)),
        ],
      },
      {
        title: 'Specifications',
        fields: [
          {
            kind: 'select',
            label: 'Framing Method',
            value: f.roofFraming,
            options: [
              { value: 'trusses', label: 'Trusses' },
              { value: 'rafters', label: 'Rafters' },
            ],
            set: again((v: string) => (f.roofFraming = v === 'trusses' ? 'trusses' : 'rafters')),
          },
          pitchField('Pitch', f.roofPitch, f.pitchDegrees, again((v: number) => (f.roofPitch = Math.max(0, v))), { max: 48 }),
          cb('Pitch in Degrees', f.pitchDegrees, again((v) => (f.pitchDegrees = v))),
        ],
      },
      {
        title: 'Roof Height',
        fields: [
          trusses
            ? { kind: 'length', label: 'Heel Height', value: f.heelHeight, min: 0, max: 240, set: (v) => (f.heelHeight = v) }
            : { kind: 'length', label: 'Raise Off Plate', value: f.raiseOffPlate, min: -24, max: 240, set: (v) => (f.raiseOffPlate = v) },
          { kind: 'info', label: 'Vertical Structure Depth', value: formatLength(vsd) },
          { kind: 'length', label: 'Raise/Lower All Roof Planes', value: f.raiseLower, min: -240, max: 480, set: (v) => (f.raiseLower = v) },
          cb('Ignore Top Floor', f.ignoreTopFloor, (v) => (f.ignoreTopFloor = v)),
          cb(
            'Same Roof Height at Exterior Walls',
            f.sameHeight,
            again((v) => {
              f.sameHeight = v;
              if (v) f.sameEaves = false;
            }),
          ),
          cb(
            'Same Height Eaves',
            f.sameEaves,
            again((v) => {
              f.sameEaves = v;
              if (v) f.sameHeight = false;
            }),
          ),
        ],
      },
      {
        title: 'Roof Overhang',
        fields: [
          { kind: 'length', label: 'Eave', value: f.eaveOverhang, min: 0, max: 120, set: (v) => (f.eaveOverhang = v) },
          { kind: 'length', label: 'Gable', value: f.gableOverhang, min: 0, max: 120, set: (v) => (f.gableOverhang = v) },
        ],
      },
      {
        title: 'Options',
        fields: [{ kind: 'length', label: 'Minimum Alcove Size', value: f.minAlcove, min: 0, max: 240, set: (v) => (f.minAlcove = v) }],
      },
    ],
  };
  const options: PanelDef = {
    name: 'Options',
    groups: [
      {
        title: 'Eaves',
        fields: [
          {
            kind: 'select',
            label: 'Cut',
            value: f.cut,
            options: [
              { value: 'square', label: 'Square Cut' },
              { value: 'plumb', label: 'Plumb Cut' },
            ],
            set: (v) => (f.cut = v === 'square' ? 'square' : 'plumb'),
          },
          cb('Boxed Eave', f.soffit === 'boxed', again((v) => (f.soffit = v ? 'boxed' : 'sloped'))),
          ...(f.soffit === 'boxed' ? [cb('Flush Eave', f.flushEave, (v) => (f.flushEave = v))] : []),
        ],
      },
      {
        title: 'Supply',
        fields: [
          cb('Gutter', f.gutters, again((v) => (f.gutters = v))),
          supply('edgeFlashing', 'Edge Flashing'),
          supply('ridgeVent', 'Ridge Vent'),
          supply('dripEdgeEave', 'Metal Drip Edge at Eave'),
          supply('dripEdgeGable', 'Metal Drip Edge at Gable'),
          supply('valleyFlashing', 'Valley Flashing'),
        ],
      },
    ],
  };
  const structure: PanelDef = {
    name: 'Structure',
    groups: [
      {
        title: 'Roof Structure',
        fields: [
          { kind: 'length', label: 'Structure Thickness', value: f.roofThickness, min: 1, max: 48, set: again((v: number) => (f.roofThickness = v)) },
          { kind: 'length', label: trusses ? 'Top Chord Depth' : 'Rafter Depth', value: f.rafterDepth, min: 1.5, max: 24, set: (v) => (f.rafterDepth = v) },
          { kind: 'length', label: 'Fascia Height', value: f.fasciaHeight, min: 1, max: 24, set: (v) => (f.fasciaHeight = v) },
        ],
      },
    ],
    note: 'Changes made here apply to roof planes built from now on. Rebuild the roof for them to take effect on the automatic roof.',
  };
  const tails: PanelDef = {
    name: 'Rafter Tails',
    groups: [
      {
        title: 'Rafter Tails',
        fields: [
          cb(
            'Rafter Tails',
            f.rafterTails,
            again((v) => {
              f.rafterTails = v;
              // Tails are exposed rafter ends: they need open (sloped) eaves.
              if (v) f.soffit = 'sloped';
            }),
          ),
          { kind: 'length', label: 'Extend', value: f.rafterTailLength, min: 1, max: 48, set: (v) => (f.rafterTailLength = v) },
          { kind: 'info', label: 'Note', value: 'Rafter tails show under open (unboxed) eaves.' },
        ],
      },
    ],
  };
  const caps: PanelDef = {
    name: 'Ridge Caps',
    groups: [{ title: 'Ridge Caps', fields: [cb('Ridge and Hip Caps', f.ridgeCaps, (v) => (f.ridgeCaps = v))] }],
  };
  const gutter: PanelDef = {
    name: 'Gutter',
    groups: [
      {
        title: 'Gutter',
        fields: [
          cb('Gutters and Downspouts', f.gutters, again((v) => (f.gutters = v))),
          {
            kind: 'select',
            label: 'Profile',
            value: f.gutterStyle,
            options: [
              { value: 'k', label: 'K-Style 5"' },
              { value: 'half-round', label: 'Half Round 6"' },
            ],
            set: (v) => (f.gutterStyle = v === 'half-round' ? 'half-round' : 'k'),
          },
        ],
      },
    ],
  };
  const frieze: PanelDef = {
    name: 'Frieze',
    groups: [
      {
        title: 'Frieze',
        fields: [
          cb('Frieze Under Eaves', f.frieze, again((v) => (f.frieze = v))),
          { kind: 'length', label: 'Height', value: f.friezeHeight, min: 1, max: 48, set: (v) => (f.friezeHeight = v) },
        ],
      },
    ],
  };
  const shadow: PanelDef = {
    name: 'Shadow Boards',
    groups: [
      {
        title: 'Shadow Boards',
        fields: [
          cb('Shadow Boards on Fascia', f.shadowBoards, again((v) => (f.shadowBoards = v))),
          { kind: 'length', label: 'Height', value: f.shadowBoardHeight, min: 1, max: 24, set: (v) => (f.shadowBoardHeight = v) },
        ],
      },
    ],
  };
  const materials: PanelDef = {
    name: 'Materials',
    groups: [
      {
        title: 'Materials',
        fields: [
          { kind: 'material', label: 'Roofing', value: f.roofMaterial, set: (v) => (f.roofMaterial = v ?? 'roof-shingle-charcoal') },
          { kind: 'material', label: 'Low-Slope Roofing (under 2/12)', value: f.lowSlopeMaterial, set: (v) => (f.lowSlopeMaterial = v ?? 'roof-membrane-white') },
          { kind: 'material', label: 'Fascia', value: f.fasciaMaterial, set: (v) => (f.fasciaMaterial = v ?? 'trim-white') },
          { kind: 'material', label: 'Soffit', value: f.soffitMaterial, set: (v) => (f.soffitMaterial = v ?? 'trim-white') },
          { kind: 'material', label: 'Gutter', value: f.gutterMaterial, set: (v) => (f.gutterMaterial = v ?? 'trim-white') },
          { kind: 'material', label: 'Ceiling Planes', value: f.ceilingMaterial, set: (v) => (f.ceilingMaterial = v ?? 'paint-ceiling') },
        ],
      },
    ],
  };
  const styles: PanelDef = {
    name: 'Roof Styles',
    groups: [
      {
        title: 'Roof Style',
        fields: [
          { kind: 'select', label: 'Style', value: f.style, options: STYLE_OPTIONS, set: again((v: string) => (f.style = v as RoofStyle)) },
          {
            kind: 'info',
            label: 'Note',
            value:
              f.style === 'keep'
                ? 'Each exterior wall bears one roof plane, hip by default; its Wall Specification > Roof panel sets gables, pitches and upper pitches.'
                : 'Sets the roof directives of every exterior wall to this style when the roof is built (Build Roof Planes).',
          },
        ],
      },
    ],
  };
  return [roof, options, structure, tails, caps, gutter, frieze, shadow, materials, styles];
}

/** A fresh form from the plan's settings. */
export function buildRoofForm(app: App): BuildRoofForm {
  const rs = roofSettings(app.store.data.settings);
  return { ...rs, supply: { ...rs.supply }, build: false, style: 'keep' };
}

let open = false;

/** Build > Roof > Build Roof… */
export function openBuildRoof(app: App): Promise<void> {
  if (open || isDialogOpen()) return Promise.resolve();
  open = true;
  const f = buildRoofForm(app);
  return new Promise((resolve) => {
    let dlg: PaneledDialog | null = null;
    const finish = (ok: boolean): void => {
      dlg?.close();
      open = false;
      if (ok) applyBuildRoof(app, f);
      resolve();
    };
    dlg = new PaneledDialog({
      title: 'Build Roof',
      key: 'roofs:build',
      className: 'roofs-build-dialog',
      width: 720,
      height: 660,
      panels: () => buildRoofPanels(f, () => dlg?.refresh()),
      onOk: () => finish(true),
      onCancel: () => finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: 'Help: Build Roof',
          width: '520px',
          body: [
            'The settings in this dialog are the defaults for automatic roofs and for roof and ceiling planes you draw.',
            'Check Build Roof Planes and click OK to build (or rebuild) the automatic roof over the exterior walls. Each exterior wall bears a roof plane, hip by default; set gables, pitches and other directives in the Wall Specification dialog > Roof panel, or pick a style on the Roof Styles panel.',
            'Retain Manually Drawn / Edited Automatic Roof Planes keep those planes when the roof is rebuilt. With Auto Rebuild Roofs on, the roof follows every change to the exterior walls.',
          ].join('\n\n'),
          buttons: [{ id: 'ok', label: 'OK', primary: true }],
        }),
    });
  });
}

/** OK: store the settings, apply a style and rebuild when asked. One undo step. */
export function applyBuildRoof(app: App, f: BuildRoofForm): void {
  const before = (app.store.data.roofPlanes ?? []).length;
  app.store.commit((d) => {
    const s = d.settings as unknown as Record<string, unknown>;
    const keepPitch = f.style === 'flat' ? roofSettings(d.settings).roofPitch : f.roofPitch;
    storeRoofSettings(s, { ...f, roofPitch: keepPitch });
    if (f.build) {
      applyRoofStyle(d, f.style, f.roofPitch, roofSettings(d.settings));
      rebuildNow(d);
    }
  });
  if (!f.build) return;
  const n = (app.store.data.roofPlanes ?? []).filter((p) => p.auto).length;
  if (n) app.ui.toast(`Built ${n} roof plane${n === 1 ? '' : 's'}.`, 'success');
  else app.ui.toast(before ? 'No roof planes were built: the exterior walls do not enclose an area.' : 'No closed exterior walls to roof yet.', 'info');
}
