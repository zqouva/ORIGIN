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

test('rename updates entry and build references without changing source text', async () => {
  const { renameProjectFile } = await import('./codeProject');
  const renamed = renameProjectFile(sample, 'src/main.cpp', 'src/app.cpp');
  assert.equal(renamed.entry, 'src/app.cpp');
  assert.deepEqual(renamed.buildSources, ['src/app.cpp']);
  assert.equal(renamed.files[0].content, sample.files[0].content);
  assert.equal(sample.entry, 'src/main.cpp');
  assert.throws(() => renameProjectFile(sample, 'src/main.cpp', 'src/util.h'), /Duplicate/);
  assert.throws(() => renameProjectFile(sample, 'missing', 'x'), /no longer exists/);
  assert.throws(() => renameProjectFile(sample, 'src/util.h', '../invalid'), /invalid path/);
  const python: CodeProject = {format:'origincode', version:1, language:'python', entry:'main.py', buildSources:[], pythonWat:'old.wat', files:[{path:'main.py',content:''},{path:'old.wat',content:'(module)'}]};
  assert.equal(renameProjectFile(python, 'old.wat', 'new.wat').pythonWat, 'new.wat');
  assert.throws(() => renameProjectFile(python, 'old.wat', 'new.txt'), /WAT/);
});

test('project search finds bounded literal occurrences with file and line positions', async () => {
  const { searchProjectFiles } = await import('./codeProject');
  const files = [{path:'a.cpp',content:'Cat cat\n[.*] cat'}, {path:'b.cpp',content:'CAT'}];
  assert.deepEqual(searchProjectFiles(files, 'cat', false, 2), {results:[{path:'a.cpp',line:1,column:1,preview:'Cat cat'},{path:'a.cpp',line:1,column:5,preview:'Cat cat'}],truncated:true});
  assert.equal(searchProjectFiles(files, 'CAT', true).results.length, 1);
  assert.equal(searchProjectFiles(files, '[.*]').results[0].line, 2);
  assert.deepEqual(searchProjectFiles(files, ''), {results:[],truncated:false});
});

test('replace all treats search and replacement as literal text and is atomic', async () => {
  const { replaceProjectText } = await import('./codeProject');
  const input: CodeProject = {...sample, files:[{path:'src/main.cpp',content:'cat CAT [.*] cat'}, sample.files[1]]};
  const replaced = replaceProjectText(input, 'cat', '$&', false);
  assert.equal(replaced.count, 3);
  assert.equal(replaced.project.files[0].content, '$& $& [.*] $&');
  assert.equal(input.files[0].content, 'cat CAT [.*] cat');
  assert.equal(replaceProjectText(input, '[.*]', 'x').project.files[0].content, 'cat CAT x cat');
  assert.equal(replaceProjectText(input, 'cat', '', true).count, 2);
  assert.throws(() => replaceProjectText(input, '', 'x'), /search term/);
  assert.throws(() => replaceProjectText({...input, files:[{path:'src/main.cpp',content:'a'.repeat(10001)}, sample.files[1]]}, 'a', 'b'), /Too many/);
});
