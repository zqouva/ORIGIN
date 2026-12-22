import test from 'node:test';
import assert from 'node:assert/strict';
import { resolveTerminalPath, terminalDirectoryExists, terminalList } from './terminal';
const files = [{path:'src/main.py',content:'print(1)'},{path:'src/lib/a.py',content:''},{path:'README.md',content:''}];
test('terminal paths cannot escape the virtual project and listing is scoped', () => {
  assert.equal(resolveTerminalPath('src/lib','../main.py'), 'src/main.py');
  assert.equal(resolveTerminalPath('src','/README.md'), 'README.md');
  assert.throws(() => resolveTerminalPath('', '../secret'), /project root/);
  assert.deepEqual(terminalList(files, 'src'), ['lib/','main.py']);
  assert.equal(terminalDirectoryExists(files, 'src/lib'), true);
  assert.equal(terminalDirectoryExists(files, 'src/main.py'), false);
});
