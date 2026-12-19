// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: WASI host for the pinned browser Miri runtime
// @purpose: execute trusted single-file Rust examples locally
// @timestamp: 2026-12-06
// The sysroot layout and Miri flags are adapted from MIT-licensed live-codes/rubri.
// Copyright (c) 2024 [fullname]; see licenses/rubri/LICENSE.
import { ConsoleStdout, Directory, File, OpenFile, PreopenDirectory, WASI, WASIProcExit, type Inode } from '@bjorn3/browser_wasi_shim';
import { validCodePath, type CodeFile } from './codeProject';

const miriName = 'bin/miri.opt.1718474653.wasm';
const libDir = 'lib/rustlib/x86_64-unknown-linux-gnu/lib';
const libraries = [
  'libaddr2line-b8754aeb03c02354.rlib', 'libadler-05c3545f6cd12159.rlib', 'liballoc-0dab879bc41cd6bd.rlib',
  'libcfg_if-c7fd2cef50341546.rlib', 'libcompiler_builtins-a99947d020d809d6.rlib', 'libcore-4b8e8a815d049db3.rlib',
  'libgetopts-bbb75529e85d129d.rlib', 'libgimli-598847d27d7a3cbf.rlib', 'libhashbrown-d2ff91fdf93cacb2.rlib',
  'liblibc-dc63949c664c3fce.rlib', 'libmemchr-2d3a423be1a6cb96.rlib', 'libminiz_oxide-b109506a0ccc4c6a.rlib',
  'libobject-7b48def7544c748b.rlib', 'libpanic_abort-c93441899b93b849.rlib', 'libpanic_unwind-11d9ba05b60bf694.rlib',
  'libproc_macro-1a7f7840bb9983dc.rlib', 'librustc_demangle-59342a335246393d.rlib',
  'librustc_std_workspace_alloc-552b185085090ff6.rlib', 'librustc_std_workspace_core-5d8a121daa7eeaa9.rlib',
  'librustc_std_workspace_std-97f43841ce452f7d.rlib', 'libstd-bdedb7706a556da2.rlib', 'libstd-bdedb7706a556da2.so',
  'libstd_detect-cca21eebc4281add.rlib', 'libsysroot-f654e185be3ffebd.rlib', 'libtest-f06fa3fbc201c558.rlib',
  'libunicode_width-19a0dcd589fa0877.rlib', 'libunwind-747b693f90af9445.rlib',
];
const args = ['miri', '--sysroot', '/sysroot', 'main.rs', '--target', 'x86_64-unknown-linux-gnu', '--edition', '2021',
  '-Zmir-opt-level=3', '-Zmiri-ignore-leaks', '-Zmiri-permissive-provenance', '-Zmiri-preemption-rate=0',
  '-Zmiri-disable-alignment-check', '-Zmiri-disable-data-race-detector', '-Zmiri-disable-stacked-borrows',
  '-Zmiri-disable-validation', '-Zmir-emit-retag=false', '-Zmiri-disable-isolation', '-Zmiri-panic-on-unsupported', '--color=never'];
const outputLimit = 32000;

async function readAsset(url: string, cache: Cache | null): Promise<Uint8Array> {
  const decompress = async (response: Response) => {
    if (!response.body || typeof DecompressionStream === 'undefined') throw new Error('This browser cannot decompress the Rust runtime.');
    const size = Number(response.headers.get('content-length') ?? 0);
    if (size > 128 * 1024 * 1024) throw new Error('A Rust runtime asset exceeds the size limit.');
    return new Uint8Array(await new Response(response.body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());
  };
  const cached = await cache?.match(url);
  if (cached) {
    try { return await decompress(cached); }
    catch { await cache?.delete(url); }
  }
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Cannot load Rust runtime: HTTP ${response.status}.`);
  const saved = cache ? response.clone() : null;
  const bytes = await decompress(response);
  if (saved && cache) void cache.put(url, saved).catch(() => {});
  return bytes;
}

export async function loadRustRuntime(base: string, progress: (loaded: number, total: number) => void = () => {}) {
  let cache: Cache | null = null;
  try { if (typeof caches !== 'undefined') cache = await caches.open('origin-rust-miri-0.1.0'); } catch { /* cache is optional */ }
  const paths = [miriName, ...libraries.map((name) => `${libDir}/${name}`)];
  const results = new Map<string, Uint8Array>();
  let next = 0, loaded = 0;
  await Promise.all(Array.from({ length: 4 }, async () => {
    while (next < paths.length) {
      const path = paths[next++];
      results.set(path, await readAsset(new URL(`${path}.gz`, base).href, cache));
      progress(++loaded, paths.length);
    }
  }));
  const module = await WebAssembly.compile(results.get(miriName)! as BufferSource);
  const libraryFiles = new Map<string, Inode>(libraries.map((name) => [name, new File(results.get(`${libDir}/${name}`)!)]));
  return {
    async run(code: string, input = '', files: CodeFile[] = [], entry = 'main.rs') {
      if (!validCodePath(entry)) throw new Error('Invalid Rust entry path.');
      const encoder = new TextEncoder();
      const out: Uint8Array[] = [], err: Uint8Array[] = [];
      let outSize = 0, errSize = 0;
      const capture = (stream: Uint8Array[], size: number, data: Uint8Array) => {
        const copy = data.slice(0, Math.max(0, outputLimit - size));
        if (copy.length) stream.push(copy);
        return size + copy.length;
      };
      const sysroot = new Map<string, Inode>([['lib', new Directory([['rustlib', new Directory([
        ['x86_64-unknown-linux-gnu', new Directory([['lib', new Directory(libraryFiles)]])],
        ['wasm32-wasi', new Directory([['lib', new Directory([])]])],
      ])]])]]);
      const sourceRoot = new Map<string, Inode>();
      for (const source of [...files.filter((file) => file.path !== entry), { path: entry, content: code }]) {
        if (!validCodePath(source.path)) throw new Error('Invalid Rust source path.');
        const parts = source.path.split('/'); let dir = sourceRoot;
        for (const part of parts.slice(0, -1)) {
          const existing = dir.get(part);
          if (existing && !(existing instanceof Directory)) throw new Error('Rust file/directory conflict.');
          const child = existing instanceof Directory ? existing : new Directory(new Map());
          dir.set(part, child); dir = child.contents;
        }
        dir.set(parts[parts.length - 1], new File(encoder.encode(source.content)));
      }
      const fds = [new OpenFile(new File(encoder.encode(input))),
        new ConsoleStdout((chunk) => { outSize = capture(out, outSize, chunk); }),
        new ConsoleStdout((chunk) => { errSize = capture(err, errSize, chunk); }),
        new PreopenDirectory('/tmp', new Map()), new PreopenDirectory('/sysroot', sysroot),
        new PreopenDirectory('/', sourceRoot)];
      const runArgs = [...args]; runArgs[3] = entry;
      const wasi = new WASI(runArgs, [], fds, { debug: false });
      const instance = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi.wasiImport });
      let exitCode = 0, trap: string | null = null;
      try { exitCode = wasi.start(instance as unknown as Parameters<WASI['start']>[0]); }
      catch (error) {
        if (error instanceof WASIProcExit) exitCode = error.code;
        else { trap = error instanceof Error ? error.message : String(error); exitCode = 101; }
      }
      const decode = (chunks: Uint8Array[]) => { const decoder = new TextDecoder(); return chunks.map((chunk) => decoder.decode(chunk, { stream: true })).join('') + decoder.decode(); };
      return { stdout: decode(out), stderr: decode(err), exitCode, trap };
    },
  };
}
