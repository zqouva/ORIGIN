// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: Rust interpreter worker
// @purpose: keep local trusted Rust execution off the interface thread
// @timestamp: 2026-12-06
import { loadRustRuntime } from './rustRuntime';
import { validateCodeProject, type CodeProject } from './codeProject';
let runtime: Awaited<ReturnType<typeof loadRustRuntime>> | undefined;
self.onmessage = async (event: MessageEvent<{ type: string; base: string; project: CodeProject; input: string }>) => {
  try {
    if (event.data.type === 'init') {
      runtime = await loadRustRuntime(event.data.base, (loaded, total) => self.postMessage({ type: 'progress', loaded, total }));
      self.postMessage({ type: 'ready' });
    } else if (event.data.type === 'run' && runtime) {
      const project = validateCodeProject(event.data.project);
      const code = project.files.find((file) => file.path === project.entry)!.content;
      self.postMessage({ type: 'result', ...await runtime.run(code, event.data.input, project.files, project.entry) });
    }
  } catch (error) { self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) }); }
};
export {};
