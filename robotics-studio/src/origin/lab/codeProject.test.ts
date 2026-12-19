// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: code-project validation tests
// @purpose: preserve safe project paths and reject malformed archives
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isSupportedProjectTextFile, validateCodeProject, type CodeProject } from './codeProject';
const sample: CodeProject = { format: 'origincode', version: 1, language: 'cpp', entry: 'src/main.cpp', files: [{ path: 'src/main.cpp', content: 'int main() {}' }, { path: 'src/util.h', content: '' }], buildSources: ['src/main.cpp'], includeDirs: [] };
test('round trips a multifile project and rejects unsafe paths and collisions', () => {
  assert.deepEqual(validateCodeProject(JSON.parse(JSON.stringify(sample))), sample);
  assert.throws(() => validateCodeProject({ ...sample, files: [...sample.files, { path: '../secret', content: '' }] }), /invalid path/i);
  assert.throws(() => validateCodeProject({ ...sample, files: [...sample.files, sample.files[0]] }), /Duplicate/);
  assert.throws(() => validateCodeProject({ ...sample, files: [...sample.files, { path: 'src', content: '' }] }), /conflicts/);
  assert.throws(() => validateCodeProject({ ...sample, entry: 'missing' }), /entry/);
  assert.throws(() => validateCodeProject({ ...sample, includeDirs: ['../bad'] }), /include directories/);
  assert.deepEqual(validateCodeProject({ ...sample, includeDirs: ['thirdparty/headers'] }).includeDirs, ['thirdparty/headers']);
  assert.throws(() => validateCodeProject({ ...sample, buildSources: ['missing'] }), /build source/);
});

test('folder import recognizes SDK text and excludes native binaries', () => {
  for (const name of ['include/dds/dds.h', 'example/main.cpp', 'LICENSE', 'CMakeLists.txt', 'config/robot.yaml']) assert.equal(isSupportedProjectTextFile(name), true, name);
  for (const name of ['lib/libunitree.a', 'lib/libdds.so.1', 'data/motion.seq', 'image.png']) assert.equal(isSupportedProjectTextFile(name), false, name);
});

test('preserves and validates selected Python WebAssembly module', () => {
  const project: CodeProject = { format: 'origincode', version: 1, language: 'python', entry: 'main.py', buildSources: [], pythonWat: 'math.wat', files: [{ path: 'main.py', content: '' }, { path: 'math.wat', content: '(module)' }] };
  assert.equal(validateCodeProject(project).pythonWat, 'math.wat');
  assert.throws(() => validateCodeProject({ ...project, pythonWat: 'absent.wat' }), /WAT/);
  assert.throws(() => validateCodeProject({ ...project, pythonWat: 'main.py' }), /WAT/);
  assert.throws(() => validateCodeProject({ ...project, language: 'rust' }), /WAT/);
});
