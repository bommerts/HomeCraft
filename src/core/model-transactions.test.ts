// PlanStore transactions: many commits, one undo step (Specification dialogs).

import { describe, expect, it } from 'vitest';
import { PlanStore, samplePlan } from './model';

function store(): PlanStore {
  const s = new PlanStore();
  s.load(samplePlan());
  return s;
}

const height = (s: PlanStore): number => s.data.walls[0].height;

describe('PlanStore transactions', () => {
  it('apply commits at once but record one undo step on commit', () => {
    const s = store();
    const h0 = height(s);
    let events = 0;
    s.onChange(() => events++);
    s.beginTransaction();
    expect(s.inTransaction).toBe(true);
    s.commit((d) => (d.walls[0].height = h0 + 1));
    s.commit((d) => (d.walls[0].height = h0 + 2));
    expect(height(s)).toBe(h0 + 2);
    expect(events).toBe(2);
    expect(s.canUndo).toBe(false);
    expect(s.commitTransaction()).toBe(true);
    expect(s.inTransaction).toBe(false);
    expect(s.canUndo).toBe(true);
    s.undo();
    expect(height(s)).toBe(h0);
    expect(s.canUndo).toBe(false);
    s.redo();
    expect(height(s)).toBe(h0 + 2);
  });

  it('roll back to the state at the start', () => {
    const s = store();
    const before = JSON.stringify(s.data);
    s.commit((d) => (d.walls[0].height += 5));
    const afterFirst = JSON.stringify(s.data);
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height += 1));
    s.commit((d) => d.walls.splice(1, 1));
    s.rollbackTransaction();
    expect(JSON.stringify(s.data)).toBe(afterFirst);
    // The earlier step is still the only one.
    s.undo();
    expect(JSON.stringify(s.data)).toBe(before);
    expect(s.canUndo).toBe(false);
  });

  it('records nothing when nothing changed, and keeps the redo stack', () => {
    const s = store();
    s.commit((d) => (d.walls[0].height += 1));
    s.undo();
    expect(s.canRedo).toBe(true);
    s.beginTransaction();
    expect(s.commitTransaction()).toBe(false);
    expect(s.canUndo).toBe(false);
    expect(s.canRedo).toBe(true);
  });

  it('folds drag previews into the transaction', () => {
    const s = store();
    const h0 = height(s);
    s.beginTransaction();
    s.beginPreview();
    s.preview((d) => (d.walls[0].height = h0 + 3));
    s.endPreview();
    expect(s.canUndo).toBe(false);
    s.commitTransaction();
    s.undo();
    expect(height(s)).toBe(h0);
  });

  it('ignores undo and redo while open', () => {
    const s = store();
    const h0 = height(s);
    s.commit((d) => (d.walls[0].height = h0 + 1));
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height = h0 + 2));
    s.undo();
    expect(height(s)).toBe(h0 + 2);
    s.rollbackTransaction();
    expect(height(s)).toBe(h0 + 1);
  });

  it('nests: an inner rollback restores the inner start only', () => {
    const s = store();
    const h0 = height(s);
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height = h0 + 1));
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height = h0 + 2));
    s.rollbackTransaction();
    expect(height(s)).toBe(h0 + 1);
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height = h0 + 3));
    s.commitTransaction();
    expect(s.canUndo).toBe(false);
    s.commitTransaction();
    s.undo();
    expect(height(s)).toBe(h0);
  });

  it('rolls back an edit that throws without leaving the transaction', () => {
    const s = store();
    const h0 = height(s);
    s.beginTransaction();
    s.commit((d) => (d.walls[0].height = h0 + 1));
    expect(() =>
      s.commit((d) => {
        d.walls[0].height = 1;
        throw new Error('boom');
      }),
    ).toThrow('boom');
    expect(height(s)).toBe(h0 + 1);
    expect(s.inTransaction).toBe(true);
    s.commitTransaction();
    s.undo();
    expect(height(s)).toBe(h0);
  });

  it('loading a plan closes any transaction', () => {
    const s = store();
    s.beginTransaction();
    s.load(samplePlan());
    expect(s.inTransaction).toBe(false);
  });

  it('lets listeners unsubscribe', () => {
    const s = store();
    let n = 0;
    const off = s.onChange(() => n++);
    s.commit((d) => (d.walls[0].height += 1));
    off();
    s.commit((d) => (d.walls[0].height += 1));
    expect(n).toBe(1);
  });
});
