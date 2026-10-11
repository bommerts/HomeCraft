// Annotations: dimensions (manual, end-to-end, interior, angular, tape
// measure, auto exterior and interior, temporary dimensions you can type
// into), text, callouts, labels, arrows, the north arrow and revision
// clouds. Menu Annotate > Dimensions / Text; toolbar groups Dimensions and
// Text; layers dimensions, dimensions-auto, text and annotations; and a
// "Dimensioned Plan" layer set.

import { registerDefaultsSection, registerFeature, registerLayer, registerPrefsSection, registerToolGroup } from '../../core/registry';
import { formatLength } from '../../core/units';
import './data';
import './draw';
import './dim-entity';
import './anno-entity';
import './dim-tools';
import './anno-tools';
import './overlay';
import { closeInlineEditors } from './inline';
import { dimDefaultsFields, TEMP_DIMS_PREF, tempDimsOn } from './dim-tools';
import { textSizeDefault } from './data';
import { TEXT_SIZES } from './types';

registerLayer({ id: 'dimensions', name: 'Dimensions', group: 'Annotation', order: 80 });
registerLayer({ id: 'dimensions-auto', name: 'Auto Dimensions', group: 'Annotation', order: 81 });
registerLayer({ id: 'text', name: 'Text, Callouts & Labels', group: 'Annotation', order: 86 });
registerLayer({ id: 'annotations', name: 'Arrows, North Arrow & Clouds', group: 'Annotation', order: 87 });

registerToolGroup({ id: 'dimensions', label: 'Dimensions', order: 80 });
registerToolGroup({ id: 'text', label: 'Text', order: 85 });

registerDefaultsSection({
  id: 'dimensions',
  title: 'Dimensions',
  order: 80,
  fields: (app) => dimDefaultsFields(app),
});

registerDefaultsSection({
  id: 'text',
  title: 'Text',
  order: 85,
  fields: (app) => [
    {
      kind: 'select',
      label: 'Text size',
      value: String(textSizeDefault(app.store.data.settings)),
      options: [
        ...TEXT_SIZES.map((t) => ({ value: String(t.value), label: `${t.label} (${formatLength(t.value)})` })),
        ...(TEXT_SIZES.some((t) => t.value === textSizeDefault(app.store.data.settings))
          ? []
          : [{ value: String(textSizeDefault(app.store.data.settings)), label: formatLength(textSizeDefault(app.store.data.settings)) }]),
      ],
      set: (v) =>
        app.store.commit((d) => {
          d.settings.textDefaults = { ...(d.settings.textDefaults ?? { size: 6 }), size: Number(v) };
        }),
    },
  ],
});

registerPrefsSection({
  id: 'annotations',
  title: 'Dimensions',
  order: 40,
  fields: (app) => [
    {
      kind: 'checkbox',
      label: 'Show temporary dimensions for the selected object, door, window or wall',
      value: tempDimsOn(app),
      set: (v) => app.prefs.set(TEMP_DIMS_PREF, v),
    },
  ],
});

registerFeature({
  id: 'annotations',
  init(app) {
    // An open inline editor never outlives a tool change, a new plan or a floor change.
    app.editor.onToolChange(() => closeInlineEditors(true));
    app.store.onLoad(() => closeInlineEditors(false));
  },
});
