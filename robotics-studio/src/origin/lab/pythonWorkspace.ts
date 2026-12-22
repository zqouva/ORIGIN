// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: Python project mounting
// @purpose: execute Python modules from an isolated virtual filesystem
// @timestamp: 2026-12-06
import type { PyodideInterface } from 'pyodide';
import robotApiSource from './originRobotApi.py?raw';
import type { RobotSnapshot } from './robotReferences';
import { validateCodeProject, type CodeProject } from './codeProject';

export type PythonDebugBridge = { should_pause: (path: string, line: number, depth: number) => boolean; pause: (path: string, line: number, state: string, depth: number) => void };

export async function runPythonProject(python: PyodideInterface, project: CodeProject, input: string, debug?: PythonDebugBridge, robot?: { snapshot: RobotSnapshot; setPosition: (id: string, value: number) => void }) {
  const checked = validateCodeProject(project);
  if (checked.language !== 'python') throw new Error('Select a Python project.');
  if (checked.pythonWat) {
    const wabt = await (await import('wabt')).default();
    const source = checked.files.find((file) => file.path === checked.pythonWat)!;
    const parsed = wabt.parseWat(source.path, source.content);
    let bytes: Uint8Array;
    try { parsed.resolveNames(); parsed.validate(); bytes = parsed.toBinary({}).buffer; } finally { parsed.destroy(); }
    const module = await WebAssembly.compile(bytes as BufferSource);
    if (WebAssembly.Module.imports(module).length) throw new Error('Python WAT modules with imports are not supported.');
    const instance = await WebAssembly.instantiate(module);
    const functions = Object.fromEntries(Object.entries(instance.exports).filter(([, value]) => typeof value === 'function'));
    python.registerJsModule('origin_wasm', functions);
  }
  python.FS.mkdirTree('/origin-project');
  if (robot) {
    if (checked.files.some(file => file.path === 'origin_robot.py')) throw new Error('origin_robot.py is reserved for the built-in robot API.');
    python.registerJsModule('_origin_robot', { snapshot: () => JSON.stringify(robot.snapshot), set_position: robot.setPosition });
    python.FS.writeFile('/origin-project/origin_robot.py', robotApiSource);
  }
  for (const file of checked.files) {
    const path = `/origin-project/${file.path}`, slash = path.lastIndexOf('/');
    python.FS.mkdirTree(path.slice(0, slash)); python.FS.writeFile(path, file.content);
  }
  const bytes = new TextEncoder().encode(input); let offset = 0;
  python.setStdin({ read: (target) => { const length = Math.min(target.length, bytes.length - offset); target.set(bytes.subarray(offset, offset + length)); offset += length; return length; } });
  python.FS.chdir('/origin-project');
  const filename = `/origin-project/${checked.entry}`, dir = filename.slice(0, filename.lastIndexOf('/'));
  if (debug) python.registerJsModule('origin_debug', debug);
  const traceSetup = debug ? `
import json, origin_debug
def _origin_trace(frame, event, arg):
    name = frame.f_code.co_filename
    if event != 'line' or not name.startswith('/origin-project/'):
        return _origin_trace
    depth = 0
    current = frame
    while current is not None:
        if current.f_code.co_filename.startswith('/origin-project/'):
            depth += 1
        current = current.f_back
    if origin_debug.should_pause(name, frame.f_lineno, depth):
        values = {}
        for key, value in list(frame.f_locals.items())[:40]:
            try:
                values[str(key)[:80]] = repr(value)[:160] if type(value) in (str, int, float, bool, type(None)) else '<' + type(value).__name__[:80] + '>'
            except Exception:
                values[str(key)[:80]] = '<unavailable>'
        stack = []
        current = frame
        while current is not None and len(stack) < 30:
            path = current.f_code.co_filename
            if path.startswith('/origin-project/'):
                stack.append({'path': path, 'line': current.f_lineno, 'function': current.f_code.co_name[:80]})
            current = current.f_back
        origin_debug.pause(name, frame.f_lineno, json.dumps({'locals': values, 'stack': stack}), depth)
    return _origin_trace
sys.settrace(_origin_trace)
` : '';
  await python.runPythonAsync(`import sys, runpy\nsys.path.insert(0, ${JSON.stringify('/origin-project')})\nsys.path.insert(0, ${JSON.stringify(dir)})\n${traceSetup}\ntry:\n    runpy.run_path(${JSON.stringify(filename)}, run_name='__main__')\nfinally:\n    sys.settrace(None)`);
}
