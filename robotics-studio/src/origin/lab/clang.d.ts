declare module '@live-codes/clang-wasm' {
  export function createCompiler(language: 'c' | 'cpp', options: { baseUrl?: string; std: string; onProgress?: (value: number) => void }): Promise<{
    run(code: string, input: string): Promise<{ output: string; errors: string[]; exitCode: number | null }>;
    dispose(): void;
  }>;
}
declare module '@live-codes/clang-wasm/toolchain' {
  import type { BrowserClangRuntime, BrowserClangArtifact, BrowserExecutionOptions, BrowserExecutionResult } from '@wasm-idle/llvm-core/clang';
  export const CLANG_DRIVER_DEFAULT_ARGS: string[];
  export function compilerDiagnostics(raw: string): string[];
  export function createToolchain(options?: { baseUrl?: string; onProgress?: (value: number) => void }): Promise<{
    runtime: BrowserClangRuntime;
    lock<T>(work: () => Promise<T>): Promise<T>;
    captureCompilerOutput<T>(work: () => Promise<T>): Promise<{ result?: T; raw: string; error: Error | null }>;
    execute(artifact: BrowserClangArtifact, options: BrowserExecutionOptions): Promise<BrowserExecutionResult>;
    dispose(): void;
  }>;
}
