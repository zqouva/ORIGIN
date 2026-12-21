import test from 'node:test';
import assert from 'node:assert/strict';
import { OUTLINE_MAX_PIXELS, resolveOutlinePixelRatio } from './semanticOutlineComposer';

test('caps outline render targets independently of canvas resolution', () => {
  const ratio = resolveOutlinePixelRatio(1190, 742, 2);
  assert.ok(1190 * 742 * ratio ** 2 <= OUTLINE_MAX_PIXELS + 0.01);
  assert.ok(ratio < 1.1);
  assert.equal(resolveOutlinePixelRatio(400, 300, 1), 1);
  assert.equal(resolveOutlinePixelRatio(400, 300, 2), 1.25);
  assert.ok(resolveOutlinePixelRatio(3840, 2160, 2) < 0.5);
  assert.ok(Number.isFinite(resolveOutlinePixelRatio(0, NaN, NaN)));
});
