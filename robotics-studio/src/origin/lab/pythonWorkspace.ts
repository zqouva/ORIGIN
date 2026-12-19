// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: Python project mounting
// @purpose: execute Python modules from an isolated virtual filesystem
// @timestamp: 2026-12-06
import type { PyodideInterface } from 'pyodide';
import { validateCodeProject, type CodeProject } from './codeProject';

export async function runPythonProject(python: PyodideInterface, project: CodeProject, input: string) {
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
  for (const file of checked.files) {
    const path = `/origin-project/${file.path}`, slash = path.lastIndexOf('/');
    python.FS.mkdirTree(path.slice(0, slash)); python.FS.writeFile(path, file.content);
  }
  const bytes = new TextEncoder().encode(input); let offset = 0;
  python.setStdin({ read: (target) => { const length = Math.min(target.length, bytes.length - offset); target.set(bytes.subarray(offset, offset + length)); offset += length; return length; } });
  python.FS.chdir('/origin-project');
  const filename = `/origin-project/${checked.entry}`, dir = filename.slice(0, filename.lastIndexOf('/'));
  await python.runPythonAsync(`import sys, runpy\nsys.path.insert(0, ${JSON.stringify('/origin-project')})\nsys.path.insert(0, ${JSON.stringify(dir)})\nrunpy.run_path(${JSON.stringify(filename)}, run_name='__main__')`);
}
