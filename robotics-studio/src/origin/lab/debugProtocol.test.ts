import { test } from 'node:test';
import assert from 'node:assert/strict';
import { browserResumeRequest, resumeSignal } from './debugProtocol';
test('maps supported DAP resume requests to browser worker signals', () => {
  assert.deepEqual(['stepIn', 'continue', 'next', 'stepOut'].map((command, index) => resumeSignal(browserResumeRequest(index + 1, command as 'stepIn' | 'continue' | 'next' | 'stepOut'))), [1,2,3,4]);
  assert.throws(() => resumeSignal({seq: 1, type:'request', command:'attach'}));
});
