// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: C and C++ WebAssembly compiler worker
// @purpose: compile and execute trusted multi-file examples locally
// @timestamp: 2026-12-06
import { runClangProject } from './clangWorkspace';
import type { CodeProject } from './codeProject';
import type { RobotSnapshot } from './robotReferences';
self.onmessage = async (event: MessageEvent<{ project: CodeProject; input: string; base: string; compileOnly: boolean; robot?: RobotSnapshot; coreUrl?: string }>) => {
  try {
    const { robot, coreUrl } = event.data;
    const bridge = robot && coreUrl ? { snapshot: robot, coreUrl, onPosition: (id: string, position: number) => self.postMessage({ type: 'robot-position', jointId: id, position }) } : undefined;
    const result = await runClangProject(event.data.project, event.data.input, event.data.base, (value) => self.postMessage({ type: 'progress', value }), () => self.postMessage({ type: 'started' }), event.data.compileOnly, bridge);
    const binary = result.binary?.slice().buffer ?? null;
    self.postMessage({ type: 'result', ...result, binary }, binary ? { transfer: [binary] } : undefined);
  } catch (error) { self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) }); }
};
export {};
