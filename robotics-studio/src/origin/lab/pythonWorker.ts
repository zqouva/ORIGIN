// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: browser Python execution worker
// @purpose: run trusted multi-file scripts without blocking the interface
// @timestamp: 2026-12-06
import { runPythonProject } from './pythonWorkspace';
import type { CodeProject } from './codeProject';
import type { RobotSnapshot } from './robotReferences';
self.onmessage = async (event: MessageEvent<{ project: CodeProject; input: string; base: string; debug?: { control: SharedArrayBuffer; breakpoints: Record<string, number[]> }; robot?: RobotSnapshot }>) => {
  try {
    const { project, input, base, debug, robot } = event.data;
    const { loadPyodide } = await import(/* @vite-ignore */ `${base}pyodide.mjs`) as typeof import('pyodide');
    const python = await loadPyodide({ indexURL: base, stdout: (line) => self.postMessage({ type: 'output', line }), stderr: (line) => self.postMessage({ type: 'output', line }) });
    self.postMessage({ type: 'started' });
    let mode = 1, startDepth = 0;
    const control = debug ? new Int32Array(debug.control) : null;
    let commands = 0;
    await runPythonProject(python, project, input, debug && control ? {
      should_pause: (path, line, depth) => mode === 1 || (mode === 3 && depth <= startDepth) || (mode === 4 && depth < startDepth) || (debug.breakpoints[path.replace(/^\/origin-project\//, '')] ?? []).includes(line),
      pause: (path, line, state, depth) => {
        startDepth = depth;
        self.postMessage({ type: 'debug-paused', path: path.replace(/^\/origin-project\//, ''), debugLine: line, state });
        // This worker is isolated from the UI; the UI resumes it through the shared control word.
        const result = Atomics.wait(control, 0, 0, 300000);
        if (result === 'timed-out') throw new Error('Debugger paused for too long.');
        mode = Atomics.exchange(control, 0, 0);
      },
    } : undefined, robot ? { snapshot: robot, setPosition: (id, value) => {
      if (++commands > 10000) throw new Error('Robot command limit reached (10000 per run).');
      self.postMessage({ type: 'robot-position', jointId: id, position: value });
    } } : undefined);
    self.postMessage({ type: 'done' });
  } catch (error) { self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) }); }
};
export {};
