// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: browser Clang multi-file build
// @purpose: compile actual translation units and run WASI artifacts
// @timestamp: 2026-12-06
import { createToolchain, compilerDiagnostics, CLANG_DRIVER_DEFAULT_ARGS } from '@live-codes/clang-wasm/toolchain';
import { isTranslationUnit, validateCodeProject, type CodeProject } from './codeProject';
import { createClangRobotImports, type ClangRobotBridge } from './clangRobotBridge';

export async function runClangProject(project: CodeProject, input: string, baseUrl?: string, onProgress?: (value: number) => void, onReady?: () => void, compileOnly = false, robotBridge?: ClangRobotBridge) {
  const checked = validateCodeProject(project);
  if (checked.language !== 'c' && checked.language !== 'cpp') throw new Error('Select a C or C++ project.');
  if (checked.buildSources.some((path) => !isTranslationUnit(path))) throw new Error('Build selections must be C/C++ source files.');
  if (!isTranslationUnit(checked.entry)) throw new Error('Entry must be a C/C++ source file.');
  if (!checked.buildSources.includes(checked.entry)) throw new Error('Entry file must be selected as a translation unit.');
  const active = checked.files.find((file) => file.path === checked.entry)!;
  // Files with a C-family source suffix not selected for building are excluded from
  // the compiler snapshot; headers and other files remain available to includes.
  const selected = new Set(checked.buildSources);
  const workspaceFiles = checked.files.filter((file) => !/\.(c|cc|cpp|cxx)$/.test(file.path) || selected.has(file.path));
  const toolchain = await createToolchain({ ...(baseUrl ? { baseUrl } : {}), onProgress });
  try {
    onReady?.();
    return await toolchain.lock(async () => {
      const build = await toolchain.captureCompilerOutput(() => toolchain.runtime.compileArtifact(active.content, {
        language: checked.language === 'c' ? 'C' : 'CPP', activePath: checked.entry, workspaceFiles,
        cppVersion: '20', cVersion: '17',
        compileArgs: [...CLANG_DRIVER_DEFAULT_ARGS, '-I.', ...(checked.includeDirs ?? []).map((dir) => `-I${dir}`)],
      }));
      const diagnostics = compilerDiagnostics(build.raw);
      if (build.error || !build.result) return { output: '', errors: diagnostics.length ? diagnostics : [String(build.error)], exitCode: null, binary: null };
      if (compileOnly) return { output: 'Compiled WASI WebAssembly.', errors: diagnostics, exitCode: 0, binary: build.result.bytes as Uint8Array };
      let delivered = false;
      const result = await toolchain.execute(build.result, { stdin: () => { if (delivered || !input) return null; delivered = true; return input; }, files: checked.files.map((file) => ({ path: file.path, contents: file.content })), extraImports: context => createClangRobotImports(context, robotBridge) });
      return { output: [result.stdout, result.stderr].filter(Boolean).join(''), errors: diagnostics, exitCode: result.exitCode, binary: build.result.bytes as Uint8Array };
    });
  } finally { toolchain.dispose(); }
}
