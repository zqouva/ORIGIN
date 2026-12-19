// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: published event registration screening tests
// @purpose: verify event-specific thresholds without inferring robot eligibility
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { screenBeijing2026Event } from './eventRules';

test('sanda uses separate registration, represented-unit and arrival checks', () => {
  assert.equal(screenBeijing2026Event('sanda', { registered: 3, representedUnits: 2, arrived: 2 }).competitionFormat, 'Three registered: round-robin format specified.');
  assert.equal(screenBeijing2026Event('sanda', { registered: 4, representedUnits: 2, arrived: 3 }).competitionFormat, 'More than three registered: single-elimination format specified.');
  assert.equal(screenBeijing2026Event('sanda', { registered: 3, representedUnits: 1, arrived: 3 }).status, 'blocked');
  assert.equal(screenBeijing2026Event('sanda', { registered: 3, representedUnits: 2, arrived: 1 }).status, 'blocked');
});
test('taolu checks the specified three-entrant case and does not infer an unspecified case', () => {
  assert.equal(screenBeijing2026Event('taolu', { registered: 3, representedUnits: 2, arrived: 2 }).status, 'blocked');
  assert.deepEqual(screenBeijing2026Event('taolu', { registered: 3, representedUnits: 2, arrived: 3 }), { status: 'review', findings: [], notes: [], competitionFormat: null });
  const ambiguous = screenBeijing2026Event('taolu', { registered: 4, representedUnits: 2, arrived: 2 });
  assert.equal(ambiguous.status, 'review');
  assert.equal(ambiguous.notes.length, 1);
});
test('rejects inconsistent or non-integer counts', () => {
  assert.throws(() => screenBeijing2026Event('sanda', { registered: 2, representedUnits: 3, arrived: 0 }));
  assert.throws(() => screenBeijing2026Event('taolu', { registered: 3, representedUnits: 2, arrived: 4 }));
  assert.throws(() => screenBeijing2026Event('taolu', { registered: 3.5, representedUnits: 1, arrived: 0 }));
});
