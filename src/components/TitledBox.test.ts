import { test } from 'node:test';
import assert from 'node:assert/strict';
import { topBorderParts } from './TitledBox.js';

const len = (p: ReturnType<typeof topBorderParts>): number =>
  p.lead.length + p.title.length + p.extra.length + p.tail.length;

test('top border segments always sum to exactly width', () => {
  for (const width of [20, 30, 40, 80, 120]) {
    for (const title of ['', 'secrets', 'prod/db-credentials']) {
      const p = topBorderParts(title, width);
      assert.equal(len(p), width, `width=${width} title="${title}"`);
      assert.ok(p.lead.startsWith('╭'));
      assert.ok(p.tail.endsWith('╮'));
    }
  }
});

test('extra info fits within width', () => {
  const p = topBorderParts('Value', 50, 'JSON · EDIT');
  assert.equal(len(p), 50);
  assert.ok(p.extra.includes('JSON'));
});

test('over-long title is truncated to fit, still exact width', () => {
  const p = topBorderParts('a-very-long-secret-name-that-overflows', 20);
  assert.equal(len(p), 20);
  assert.ok(p.tail.endsWith('╮'));
  assert.ok(p.lead.startsWith('╭'));
});

test('extra is dropped before title when space is tight', () => {
  const p = topBorderParts('tight-title-here', 22, 'EXTRA');
  assert.equal(len(p), 22);
  assert.equal(p.extra, '');
});
