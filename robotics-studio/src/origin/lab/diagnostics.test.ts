import { test } from 'node:test';
import assert from 'node:assert/strict';
import { findSourceDiagnostics } from './diagnostics';
const files = [{path:'src/main.cpp',content:''},{path:'src/main.rs',content:''},{path:'main.py',content:''},{path:'main.wat',content:''}];
test('links compiler, interpreter and WAT diagnostics only to project files', () => {
  const text = 'src/main.cpp:4:8: error: bad\n --> src/main.rs:6:2\n  File "/origin-project/main.py", line 7, in <module>\nmain.wat:2:3: error: bad\nunknown.c:3:4: nope';
  assert.deepEqual(findSourceDiagnostics(text, files).map(({path,line,column}) => [path,line,column]), [['src/main.cpp',4,8],['src/main.rs',6,2],['main.py',7,1],['main.wat',2,3]]);
  assert.deepEqual(findSourceDiagnostics('othermain.wat:2:3', files), []);
});
