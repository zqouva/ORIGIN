import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseSnippetPack } from './snippetPack';
test('validates data-only snippets with bounded formats', () => {
  const raw = JSON.stringify({format:'origin-snippets',version:1,name:'Robot',snippets:[{name:'Hello',language:'python',text:'print(42)\n'}]});
  assert.deepEqual(parseSnippetPack(raw), {name:'Robot',snippets:[{name:'Hello',language:'python',text:'print(42)\n'}]});
  assert.throws(() => parseSnippetPack(JSON.stringify({format:'origin-snippets',version:1,name:'x',snippets:[{name:'bad',language:'javascript',text:'x'}]})));
  assert.throws(() => parseSnippetPack('x'.repeat(65537)));
  assert.throws(() => parseSnippetPack('{'));
});
