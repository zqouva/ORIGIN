// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: real local language runtime tests
// @purpose: verify compiler execution, Rust interpretation and WebAssembly assembly
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { createReadStream, readFileSync } from 'node:fs';
import { resolve, sep } from 'node:path';
import { once } from 'node:events';
import { createCompiler } from '@live-codes/clang-wasm';
import wabtFactory from 'wabt';
import { loadRustRuntime } from './rustRuntime';
import { runClangProject } from './clangWorkspace';
import { runPythonProject } from './pythonWorkspace';
import { loadPyodide } from 'pyodide';
import type { CodeProject } from './codeProject';
import crcSource, { sdkLicense } from './unitree/crcSource';

test('Clang compiles C++20 and C, takes stdin, and reports compiler errors', { timeout: 90000 }, async () => {
  const cpp = await createCompiler('cpp', { std: 'gnu++20' } as never);
  try {
    const good = await cpp.run('#include <iostream>\nint main() { int n; std::cin >> n; std::cout << n * 2 << "\\n"; }', '21\n');
    assert.equal(good.output, '42\n'); assert.equal(good.exitCode, 0);
    const bad = await cpp.run('int main( {', '');
    assert.equal(bad.exitCode, null); assert.ok(bad.errors.some((line) => line.includes('error:')));
  } finally { cpp.dispose(); }
  const c = await createCompiler('c', { std: 'gnu17' } as never);
  try { const result = await c.run('#include <stdio.h>\nint main(void) { puts("C works"); }', ''); assert.equal(result.output, 'C works\n'); }
  finally { c.dispose(); }
});

test('Miri executes Rust, accepts stdin and reports type errors', { timeout: 90000 }, async () => {
  const root = resolve('node_modules/@live-codes/wasm-rustc');
  const server = createServer((request, response) => {
    const path = resolve(root, '.' + (request.url ?? ''));
    if (!path.startsWith(root + sep) || !path.endsWith('.gz')) { response.writeHead(404).end(); return; }
    const stream = createReadStream(path); stream.on('error', () => response.writeHead(404).end()); stream.pipe(response);
  });
  server.listen(0, '127.0.0.1'); await once(server, 'listening');
  try {
    const address = server.address(); assert.ok(address && typeof address === 'object');
    const runtime = await loadRustRuntime(`http://127.0.0.1:${address.port}/`);
    const good = await runtime.run('use std::io; fn main() { let mut s = String::new(); io::stdin().read_line(&mut s).unwrap(); println!("hi {}", s.trim()); }', 'robot\n');
    assert.equal(good.stdout, 'hi robot\n'); assert.equal(good.exitCode, 0);
    const files = [{ path: 'src/main.rs', content: 'mod helpers; fn main() { println!("{}", helpers::twice(21)); }' }, { path: 'src/helpers.rs', content: 'pub fn twice(x: i32) -> i32 { x * 2 }' }];
    const multi = await runtime.run(files[0].content, '', files, 'src/main.rs');
    assert.equal(multi.stdout, '42\n'); assert.equal(multi.exitCode, 0);
    const bad = await runtime.run('fn main() { let value: i32 = "wrong"; }');
    assert.equal(bad.exitCode, 1); assert.match(bad.stderr, /mismatched types/);
  } finally { server.closeAllConnections(); await new Promise<void>((resolveClose) => server.close(() => resolveClose())); }
});

test('WABT assembles WAT into a runnable WebAssembly module', async () => {
  const wabt = await wabtFactory(); const parsed = wabt.parseWat('test.wat', '(module (func (export "main") (result i32) i32.const 42))');
  try {
    parsed.resolveNames(); parsed.validate();
    const { instance } = await WebAssembly.instantiate(parsed.toBinary({}).buffer as BufferSource);
    assert.equal((instance.exports.main as () => number)(), 42);
    assert.throws(() => wabt.parseWat('bad.wat', '(module (nope))'));
  } finally { parsed.destroy(); }
});


test('multi-file Clang project compiles real Unitree SDK header and independent translation units', { timeout: 90000 }, async () => {
  assert.equal(crcSource, readFileSync('src/origin/lab/unitree/crc.h', 'utf8'));
  assert.equal(sdkLicense, readFileSync('licenses/unitree-sdk2/LICENSE', 'utf8'));
  const project: CodeProject = { format: 'origincode', version: 1, language: 'cpp', entry: 'src/main.cpp', buildSources: ['src/main.cpp', 'src/helper.cpp', 'src/add.c'], includeDirs: ['vendor'], files: [
    { path: 'src/main.cpp', content: '#include <iostream>\n#include "helper.h"\nextern "C" int add(int,int);\nint main() { std::cout << checksum() << "," << add(2, 3) << "\\n"; }' },
    { path: 'src/helper.h', content: 'unsigned checksum();' },
    { path: 'src/add.c', content: 'int add(int a, int b) { return a + b; }' },
    { path: 'src/helper.cpp', content: '#include "helper.h"\n#include <unitree/crc.h>\nunsigned checksum() { unsigned char data[] = {1,2,3}; return crc16_core(data, 3); }' },
    { path: 'vendor/unitree/crc.h', content: readFileSync('src/origin/lab/unitree/crc.h', 'utf8') },
  ] };
  const result = await runClangProject(project, '');
  assert.deepEqual(result.errors, []); assert.equal(result.exitCode, 0); assert.equal(result.output, '24929,5\n');
  assert.ok(result.binary?.length);
});

test('Python executes imports from a nested multi-file project', { timeout: 30000 }, async () => {
  const python = await loadPyodide(); const output: string[] = [];
  python.setStdout({ batched: (line) => output.push(line) });
  await runPythonProject(python, { format: 'origincode', version: 1, language: 'python', entry: 'src/main.py', buildSources: [], files: [
    { path: 'src/main.py', content: 'from helpers import twice\nprint(twice(21))' }, { path: 'src/helpers.py', content: 'def twice(x):\n    return x * 2\n' },
  ] }, '');
  assert.deepEqual(output, ['42']);
});

test('Python calls a real multi-file WAT module in the Pyodide runtime', { timeout: 30000 }, async () => {
  const python = await loadPyodide(); const output: string[] = [];
  python.setStdout({ batched: (line) => output.push(line) });
  await runPythonProject(python, { format: 'origincode', version: 1, language: 'python', entry: 'main.py', buildSources: [], pythonWat: 'math.wat', files: [
    { path: 'main.py', content: 'from origin_wasm import twice\nprint("Python called WAT:", twice(21))' },
    { path: 'math.wat', content: '(module (func (export "twice") (param i32) (result i32) local.get 0 i32.const 2 i32.mul))' },
  ] }, '');
  assert.deepEqual(output, ['Python called WAT: 42']);
});
