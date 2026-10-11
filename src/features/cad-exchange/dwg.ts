// DWG support through the free ODA File Converter (Open Design Alliance).
// The desktop app's 'cad:convert' IPC handler (electron/main.cjs) runs the
// converter on a temporary folder; the browser has no way to read DWG.

import type { App } from '../../core/app';

export const ODA_URL = 'https://www.opendesign.com/guestfiles/oda_file_converter';

/** DWG versions the converter can write. */
export const DWG_VERSIONS = [
  { id: 'ACAD2018', label: 'AutoCAD 2018–2025' },
  { id: 'ACAD2013', label: 'AutoCAD 2013–2017' },
  { id: 'ACAD2010', label: 'AutoCAD 2010–2012' },
  { id: 'ACAD2007', label: 'AutoCAD 2007–2009' },
  { id: 'ACAD2004', label: 'AutoCAD 2004–2006' },
  { id: 'ACAD2000', label: 'AutoCAD 2000–2002' },
];

interface CadConvertResult {
  available?: boolean;
  data?: Uint8Array;
  error?: string;
  message?: string;
}

interface CadConvertApi {
  cadConvert?(opts: { probe?: boolean; data?: Uint8Array; from?: 'dwg' | 'dxf'; to?: 'dwg' | 'dxf'; version?: string }): Promise<CadConvertResult>;
}

function api(app: App): CadConvertApi | undefined {
  return app.files.desktop as unknown as CadConvertApi | undefined;
}

let cachedAvailable: boolean | null = null;

/** Is DWG conversion available (desktop app with ODA File Converter installed)? */
export async function dwgAvailable(app: App): Promise<boolean> {
  const a = api(app);
  if (!a?.cadConvert) return false;
  if (cachedAvailable !== null) return cachedAvailable;
  try {
    const r = await a.cadConvert({ probe: true });
    cachedAvailable = !!r?.available;
  } catch {
    cachedAvailable = false;
  }
  return cachedAvailable;
}

async function convert(app: App, data: Uint8Array, from: 'dwg' | 'dxf', to: 'dwg' | 'dxf', version: string): Promise<Uint8Array> {
  const a = api(app);
  if (!a?.cadConvert) throw new Error('DWG conversion needs the desktop app.');
  const r = await a.cadConvert({ data, from, to, version });
  if (r?.error === 'oda-missing') {
    cachedAvailable = false;
    throw new Error('ODA File Converter is not installed.');
  }
  if (!r?.data) throw new Error(r?.message || 'The ODA File Converter could not convert this file.');
  return r.data;
}

/** DWG bytes -> DXF bytes (AutoCAD 2018 DXF). */
export function dwgToDxf(app: App, dwg: Uint8Array): Promise<Uint8Array> {
  return convert(app, dwg, 'dwg', 'dxf', 'ACAD2018');
}

/** DXF text -> DWG bytes of the given version. */
export function dxfToDwg(app: App, dxf: string, version: string): Promise<Uint8Array> {
  return convert(app, new TextEncoder().encode(dxf), 'dxf', 'dwg', version);
}

/** Explain how to get DWG support. */
export async function showDwgHelp(app: App, kind: 'import' | 'export'): Promise<void> {
  const desktop = !!api(app)?.cadConvert;
  // Look again next time (the user may install the converter now).
  cachedAvailable = null;
  await app.ui.dialog({
    title: kind === 'import' ? 'DWG files need a converter' : 'DWG export needs a converter',
    width: '480px',
    body: (el) => {
      const p = (text: string): void => {
        const e = document.createElement('p');
        e.textContent = text;
        el.append(e);
      };
      p(
        desktop
          ? 'DWG is AutoCAD’s closed format. Open 3D House Designer reads and writes it through the free ODA File Converter from the Open Design Alliance, which was not found on this computer.'
          : 'DWG is AutoCAD’s closed format. In the desktop app, Open 3D House Designer reads and writes it through the free ODA File Converter; a web browser cannot.',
      );
      p(
        desktop
          ? 'Install the ODA File Converter (default install folder), then try again.'
          : kind === 'import'
            ? 'Save the drawing as DXF from your CAD program (File › Save As › DXF) and import that, or use the desktop app with the ODA File Converter installed.'
            : 'Export DXF instead (AutoCAD and every CAD program open it), or use the desktop app with the ODA File Converter installed.',
      );
      const link = document.createElement('p');
      link.className = 'muted';
      link.textContent = `ODA File Converter: ${ODA_URL}`;
      el.append(link);
    },
    buttons: [{ id: 'ok', label: 'OK', primary: true }],
  });
}
