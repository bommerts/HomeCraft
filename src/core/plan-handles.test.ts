import { describe, expect, it } from 'vitest';
import { handleCursor, handlePriority, hideStacked, resizeCursor, resizeFromCorner, resizeSpan, ROTATE_CURSOR, swingFromPoint, toolCursor, type PlanHandle } from './plan-handles';

const drag = (): never => {
  throw new Error('not dragged in tests');
};
const h = (kind: PlanHandle['kind'], extra: Partial<PlanHandle> = {}): PlanHandle => ({ p: { x: 0, y: 0 }, kind, drag, ...extra });

describe('Chief edit handles', () => {
  it('points resize cursors along the handle direction', () => {
    expect(resizeCursor(10, 0)).toBe('ew-resize');
    expect(resizeCursor(-10, 1)).toBe('ew-resize');
    expect(resizeCursor(0, 10)).toBe('ns-resize');
    expect(resizeCursor(0, -10)).toBe('ns-resize');
    expect(resizeCursor(10, 10)).toBe('nwse-resize');
    expect(resizeCursor(-10, -10)).toBe('nwse-resize');
    expect(resizeCursor(10, -10)).toBe('nesw-resize');
    expect(resizeCursor(0, 0)).toBe('ew-resize');
  });

  it('uses Chief pointers per handle role', () => {
    expect(handleCursor(h('move'), { x: 0, y: 0 }, null)).toBe('move');
    expect(handleCursor(h('rotate'), { x: 0, y: 0 }, null)).toBe(ROTATE_CURSOR);
    expect(handleCursor(h('edge'), { x: 50, y: 0 }, { x: 0, y: 0 })).toBe('ew-resize');
    expect(handleCursor(h('corner'), { x: 10, y: 10 }, { x: 0, y: 0 })).toBe('nwse-resize');
    // A feature's own specific cursor is kept.
    expect(handleCursor(h('corner', { cursor: 'cell' }), { x: 10, y: 10 }, { x: 0, y: 0 })).toBe('cell');
  });

  it('hides handles that would stack, keeping rotate and move first', () => {
    const items = [
      { h: h('edge'), s: { x: 0, y: 0 } },
      { h: h('move'), s: { x: 3, y: 0 } },
      { h: h('corner'), s: { x: 40, y: 0 } },
      { h: h('rotate'), s: { x: 1, y: 1 } },
      { h: h('edge'), s: { x: 44, y: 0 } },
    ];
    const kept = hideStacked(items, 9).map((k) => k.h.kind);
    expect(kept).toEqual(['move', 'corner', 'rotate']);
    expect(handlePriority({ kind: 'rotate' })).toBeLessThan(handlePriority({ kind: 'move' }));
    expect(handlePriority({ kind: 'corner', secondary: true })).toBeLessThan(handlePriority({ kind: 'corner' }));
  });

  it('resizes an opening from one jamb, the other staying put', () => {
    // Fixed jamb at 30, drag the other end to 70.4 -> 40" wide, centred at 50.
    expect(resizeSpan(30, 70.4, 0, 200)).toEqual({ offset: 50, width: 40 });
    // Dragging the left end (fixed right jamb at 100).
    expect(resizeSpan(100, 64, 0, 200)).toEqual({ offset: 82, width: 36 });
    // Never narrower than 12", never past the limits.
    expect(resizeSpan(30, 31, 0, 200)).toEqual({ offset: 36, width: 12 });
    expect(resizeSpan(30, 500, 0, 120)).toEqual({ offset: 75, width: 90 });
  });

  it('resizes a box from a corner, the opposite corner staying put', () => {
    const r = resizeFromCorner({ x: 0, y: 0 }, { x: 60.3, y: 30 }, { x: 1, y: 0 }, { x: 0, y: 1 }, 1, 1);
    expect(r).toEqual({ center: { x: 30, y: 15 }, width: 60, depth: 30 });
    const flipped = resizeFromCorner({ x: 0, y: 0 }, { x: 10, y: 10 }, { x: 1, y: 0 }, { x: 0, y: 1 }, -1, -1);
    expect(flipped.width).toBe(1);
    expect(flipped.depth).toBe(1);
  });

  it('sets the door hinge and swing from the side the pointer is on', () => {
    const u = { x: 1, y: 0 };
    const n = { x: 0, y: 1 };
    const c = { x: 0, y: 0 };
    expect(swingFromPoint(u, n, c, { x: 5, y: 5 })).toEqual({ hingeAtB: true, swingRight: false });
    expect(swingFromPoint(u, n, c, { x: -5, y: -5 })).toEqual({ hingeAtB: false, swingRight: true });
  });

  it('builds drawing-tool pointers from the tool icon', () => {
    const icon = '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M1 1h14v14H1z" fill="currentColor"/></svg>';
    const c = toolCursor(icon);
    expect(c.startsWith('url("data:image/svg+xml;utf8,')).toBe(true);
    expect(c.endsWith(' 8 8, crosshair')).toBe(true);
    const svg = decodeURIComponent(c.slice('url("data:image/svg+xml;utf8,'.length, c.indexOf('")')));
    // The nested icon has exactly one width attribute (duplicates make the SVG invalid).
    const nested = svg.slice(svg.indexOf('<svg x="14"'));
    expect(nested.match(/\swidth="/g)).toHaveLength(1);
    expect(toolCursor(undefined)).toContain('crosshair');
  });
});
