// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: Python WebAssembly runtime smoke test
// @purpose: verify actual Python execution without claiming browser integration
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { loadPyodide } from 'pyodide';

test('executes Python and captures output in the pinned runtime', async () => {
  const python = await loadPyodide();
  const output: string[] = [];
  python.setStdout({ batched: (line) => output.push(line) });
  const input = new TextEncoder().encode('robot\n'); let offset = 0;
  python.setStdin({ read: (target) => { const length = Math.min(target.length, input.length - offset); target.set(input.subarray(offset, offset + length)); offset += length; return length; } });
  await python.runPythonAsync('import math\nprint(round(math.pi, 3))\nprint(input())');
  assert.deepEqual(output, ['3.142', 'robot']);
});
