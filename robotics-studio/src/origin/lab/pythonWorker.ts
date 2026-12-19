// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: browser Python execution worker
// @purpose: run trusted multi-file scripts without blocking the interface
// @timestamp: 2026-12-06
import { runPythonProject } from './pythonWorkspace';
import type { CodeProject } from './codeProject';
self.onmessage = async (event: MessageEvent<{ project: CodeProject; input: string; base: string }>) => {
  try {
    const { project, input, base } = event.data;
    const { loadPyodide } = await import(/* @vite-ignore */ `${base}pyodide.mjs`) as typeof import('pyodide');
    const python = await loadPyodide({ indexURL: base, stdout: (line) => self.postMessage({ type: 'output', line }), stderr: (line) => self.postMessage({ type: 'output', line }) });
    self.postMessage({ type: 'started' });
    await runPythonProject(python, project, input);
    self.postMessage({ type: 'done' });
  } catch (error) { self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) }); }
};
export {};
