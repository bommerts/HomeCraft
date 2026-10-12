// Materials list lines for framing (Framing), subfloor sheets (Subfloor) and
// roof sheathing (Roofing), from the derived framing model.

import type { EstimateLine } from '../../core/registry';
import { boardFeet, lumber, stockPieces, studStock } from './lumber';
import { memberLength, type FramingModel, type Member } from './members';

const LUMBER_PER_BF = 1.15;
const IJOIST_PER_LF = 3.4;
const SUBFLOOR_SHEET = 38;
const SHEATHING_SHEET = 16;
const TRUSS_PER_FT = 6;
const SHEET_SF = 32;

const money = (n: number): number => Math.round(n * 100) / 100;

function piecePrice(size: string, inches: number): number {
  const l = lumber(size);
  return money(l.iJoist ? (inches / 12) * IJOIST_PER_LF : boardFeet(l, inches) * LUMBER_PER_BF);
}

const sizeLabel = (size: string): string => lumber(size).label;

/** A line, tagged with its floor when the estimate is split by floor. */
type FloorLine = EstimateLine & { levelId?: string };

class Tally {
  private lines = new Map<string, FloorLine>();
  /** Tag lines with the members' floors (else one line per code for the whole plan). */
  constructor(readonly byLevel = false) {}
  add({ levelId, ...line }: FloorLine): void {
    const lv = this.byLevel ? levelId : undefined;
    const key = `${line.code}|${lv ?? ''}`;
    const hit = this.lines.get(key);
    if (hit) hit.qty += line.qty;
    else this.lines.set(key, lv ? { ...line, levelId: lv } : line);
  }
  /** The floor a member belongs to: a floor or ceiling platform's own floor, else the member's. */
  floorOf(m: Member): string | undefined {
    if (!this.byLevel) return undefined;
    const a = m.owner?.match(/^(floor|ceiling):(.+)$/);
    return a ? a[2] : m.levelId;
  }
  /** Members grouped by floor (one group when not splitting by floor). */
  groups(ms: Member[]): [string | undefined, Member[]][] {
    const out = new Map<string | undefined, Member[]>();
    for (const m of ms) {
      const k = this.floorOf(m);
      const list = out.get(k);
      if (list) list.push(m);
      else out.set(k, [m]);
    }
    return [...out];
  }
  all(): FloorLine[] {
    return [...this.lines.values()];
  }
}

/** Members bought by stock length (joists, rafters...): one line per size and length. */
function byLength(t: Tally, ms: Member[], noun: string, codePrefix: string, minFeet = 8, maxFeet = 20): void {
  for (const m of ms) {
    // I-joists come in lengths up to 48'.
    const { feet, count } = stockPieces(memberLength(m), minFeet, lumber(m.size).iJoist ? 48 : maxFeet);
    t.add({
      category: 'Framing',
      item: `${sizeLabel(m.size)} ${noun}, ${feet}'`,
      code: `${codePrefix}-${m.size}-${feet}`,
      // A built-up roof beam is one member of several plies.
      qty: count * (m.role === 'roof-beam' ? m.plies ?? 1 : 1),
      unit: 'ea',
      unitCost: piecePrice(m.size, feet * 12),
      levelId: t.floorOf(m),
    });
  }
}

/** Members bought as linear footage cut from 16' boards (plates, rims, subfascia, blocking). */
function byBoards(t: Tally, all: Member[], noun: string, codePrefix: string, boardFeetLong = 16): void {
  for (const [levelId, ms] of t.groups(all)) {
    const lf = new Map<string, number>();
    for (const m of ms) lf.set(m.size, (lf.get(m.size) ?? 0) + memberLength(m));
    for (const [size, inches] of lf) {
      const qty = Math.ceil(inches / (boardFeetLong * 12) - 1e-6);
      if (qty <= 0) continue;
      t.add({
        category: 'Framing',
        item: `${sizeLabel(size)} ${noun}, ${boardFeetLong}'`,
        code: `${codePrefix}-${size}-${boardFeetLong}`,
        qty,
        unit: 'ea',
        unitCost: piecePrice(size, boardFeetLong * 12),
        notes: `${Math.round(inches / 12)} lf`,
        levelId,
      });
    }
  }
}

export function framingEstimate(model: FramingModel, opts: { byLevel?: boolean } = {}): FloorLine[] {
  const t = new Tally(!!opts.byLevel);
  const of = (...roles: Member['role'][]): Member[] => model.members.filter((m) => roles.includes(m.role));

  // Studs by size and precut / stock length.
  for (const m of of('stud', 'end-stud', 'corner-stud', 'king', 'jack')) {
    const stock = studStock(memberLength(m));
    t.add({
      category: 'Framing',
      item: `${m.size} stud, ${stock.label}`,
      code: `stud-${m.size}-${stock.code}`,
      qty: 1,
      unit: 'ea',
      unitCost: piecePrice(m.size, stock.length),
      levelId: t.floorOf(m),
    });
  }
  // Cripples are cut from 8' precuts.
  for (const [levelId, ms] of t.groups(of('cripple'))) {
    const cripples = new Map<string, number>();
    for (const m of ms) cripples.set(m.size, (cripples.get(m.size) ?? 0) + memberLength(m));
    for (const [size, inches] of cripples) {
      t.add({
        category: 'Framing',
        item: `${size} stud, 92 5/8" precut (cripples)`,
        code: `cripple-${size}`,
        qty: Math.ceil(inches / 92.625 - 1e-6),
        unit: 'ea',
        unitCost: piecePrice(size, 92.625),
        notes: `${Math.round(inches / 12)} lf of cripples`,
        levelId,
      });
    }
  }
  byBoards(t, of('bottom-plate', 'top-plate', 'rough-sill'), 'plate', 'plate');

  // Headers by size and length (one line item per built-up header).
  const headers = new Map<string, Member[]>();
  for (const m of of('header')) {
    // The plies of one header belong to the same opening.
    const key = `${m.ref?.id ?? `${m.a.x.toFixed(1)},${m.a.z.toFixed(1)}`}|${m.size}`;
    const list = headers.get(key) ?? [];
    list.push(m);
    headers.set(key, list);
  }
  for (const plies of headers.values()) {
    const m = plies[0];
    const { feet } = stockPieces(memberLength(m), 4, 20);
    const n = plies.length;
    t.add({
      category: 'Framing',
      item: `${n}-${m.size} header, ${feet}'`,
      code: `hdr-${n}-${m.size}-${feet}`,
      qty: 1,
      unit: 'ea',
      unitCost: money(piecePrice(m.size, feet * 12) * n),
      levelId: t.floorOf(m),
    });
  }

  // Floors and ceilings.
  byLength(t, of('floor-joist', 'trimmer-joist'), 'floor joist', 'joist');
  byLength(t, of('hole-header'), 'floor header', 'fhdr');
  byBoards(t, of('rim-joist'), 'rim board', 'rim');
  byBoards(t, of('blocking'), 'blocking', 'block', 8);
  byLength(t, of('ceiling-joist'), 'ceiling joist', 'cj');

  // Roofs.
  byLength(t, of('rafter'), 'rafter', 'rafter');
  byLength(t, of('roof-beam'), 'roof beam ply', 'rbeam');
  byBoards(t, of('lookout'), 'lookout', 'lookout', 8);
  byLength(t, of('general-framing'), 'framing', 'gen');
  byLength(t, of('ridge'), 'ridge board', 'ridge');
  byLength(t, of('hip'), 'hip rafter', 'hip');
  byLength(t, of('valley'), 'valley rafter', 'valley');
  byLength(t, of('collar-tie'), 'collar tie', 'ctie');
  byBoards(t, of('subfascia'), 'subfascia', 'subfascia');
  for (const tr of model.trusses) {
    t.add({
      category: 'Framing',
      item: tr.label,
      code: `truss-${tr.label.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}`,
      qty: tr.count,
      unit: 'ea',
      unitCost: money((tr.span / 12) * TRUSS_PER_FT),
    });
  }

  // Subfloor sheets (4x8 3/4" OSB) and roof sheathing (4x8 7/16" OSB), with 8–10% waste.
  const floors = new Map<string | undefined, number>();
  for (const p of model.platforms) {
    const k = t.byLevel ? p.levelId : undefined;
    floors.set(k, (floors.get(k) ?? 0) + p.area);
  }
  for (const [levelId, area] of floors) {
    const floorSf = area / 144;
    if (!(floorSf > 1)) continue;
    t.add({
      category: 'Subfloor',
      item: '3/4" T&G OSB subfloor, 4x8 sheet',
      code: 'subfloor-osb-3-4',
      qty: Math.ceil((floorSf * 1.08) / SHEET_SF),
      unit: 'ea',
      unitCost: SUBFLOOR_SHEET,
      notes: `${Math.round(floorSf)} sf`,
      levelId,
    });
  }
  const roofSf = model.roofAreas.reduce((s, r) => s + r.area, 0) / 144;
  if (roofSf > 1) {
    t.add({
      category: 'Roofing',
      item: '7/16" OSB roof sheathing, 4x8 sheet',
      code: 'roof-sheathing-osb-7-16',
      qty: Math.ceil((roofSf * 1.1) / SHEET_SF),
      unit: 'ea',
      unitCost: SHEATHING_SHEET,
      notes: `${Math.round(roofSf)} sf`,
    });
  }
  return t.all().sort((a, b) => a.category.localeCompare(b.category) || a.item.localeCompare(b.item, undefined, { numeric: true }));
}
