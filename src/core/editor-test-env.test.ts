// The PlanEditor test harness itself: drawing and selecting walls with
// plan-coordinate pointer events.

import { describe, expect, it } from 'vitest';
import { createTestEditor } from './editor-test-env';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

describe('editor test harness', () => {
  it('draws a wall by click-and-drag with the wall tool and selects it with Select Objects', async () => {
    const t = await createTestEditor();
    t.setTool('wall');
    t.drag(P(0, 0), P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.key('Escape');
    t.setTool('select');
    t.click(P(120, 0));
    expect(t.sel()).toHaveLength(1);
    expect(t.sel()[0]).toMatch(/^wall:/);
    t.click(P(120, 200));
    expect(t.sel()).toEqual([]);
  });
});
