import { test } from 'node:test';
import assert from 'node:assert/strict';
import { executeRustPlayground, listRustCrates, playgroundRequest, rustCExample } from './rustPlayground';
import type { CodeProject } from './codeProject';
const options = { channel: 'stable', mode: 'debug', edition: '2021', tests: false } as const;
const signal = new AbortController().signal;

test('Playground request preserves multi-file Rust and C and uses upstream API shape', () => {
  const request = playgroundRequest(rustCExample, options, '');
  assert.equal(request.crateType, 'bin');
  assert.ok(request.code.some((file) => file.name === 'src/native.c'));
  assert.ok(request.code.some((file) => file.name === 'build.rs'));
  assert.match(request.code.find((file) => file.name === 'src/main.rs')!.content, /serde_json/);
  assert.throws(() => playgroundRequest(rustCExample, options, 'hi'), /standard input/);
  assert.throws(() => playgroundRequest({ ...rustCExample, entry: 'src/math.rs' }, options, ''), /src\/main.rs/);
  const withManifest: CodeProject = { ...rustCExample, files: [...rustCExample.files, { path: 'Cargo.toml', content: '' }] };
  assert.throws(() => playgroundRequest(withManifest, options, ''), /Cargo manifest/);
});

test('Playground execution and crate list parse real API shapes and propagate failures', async () => {
  let requestBody: Record<string, unknown> | undefined;
  const fake: typeof fetch = async (url, init) => {
    if (String(url).endsWith('/meta/crates')) return new Response(JSON.stringify({ crates: [{ name: 'serde_json', version: '1.0', id: 'serde_json' }] }));
    assert.equal(init?.method, 'POST'); assert.equal(init?.credentials, 'omit'); assert.equal(init?.signal, signal);
    requestBody = JSON.parse(String(init?.body));
    return new Response(JSON.stringify({ success: true, exitDetail: 'exit status: 0', stdout: '{"value":42}\n', stderr: '' }));
  };
  assert.equal((await executeRustPlayground(rustCExample, options, '', signal, fake)).stdout, '{"value":42}\n');
  assert.equal((requestBody?.code as unknown[]).length, 4);
  assert.deepEqual(await listRustCrates(signal, fake), ['serde_json 1.0']);
  const failed: typeof fetch = async () => new Response(JSON.stringify({ error: 'unavailable' }), { status: 503 });
  await assert.rejects(executeRustPlayground(rustCExample, options, '', signal, failed), /503.*unavailable/);
  const invalid: typeof fetch = async () => new Response('{}');
  await assert.rejects(executeRustPlayground(rustCExample, options, '', signal, invalid), /Unrecognized/);
});
