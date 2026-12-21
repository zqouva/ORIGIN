import test from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_LINK, type AssemblyState } from '@/types';
import { assignLayer, readLayers, refKey, resolveLayerRef, visualSignature } from './layers';

test('groups are exclusive and malformed layer files do not break projects', () => {
  assert.deepEqual(readLayers('{bad'), { version: 1, groups: [] });
  const visual = { ...DEFAULT_LINK.visual, meshPath: 'meshes/body.glb' };
  const ref = { componentId: 'c', linkId: 'l', index: 0, signature: visualSignature(visual) };
  const initial = { version: 1 as const, groups: [{ id: 'a', name: 'Armor', members: [] }, { id: 'b', name: 'Inner', members: [] }] };
  const first = assignLayer(initial, ref, 'a');
  const second = assignLayer(first, ref, 'b');
  assert.equal(second.groups[0].members.length, 0);
  assert.equal(refKey(second.groups[1].members[0]), refKey(ref));
  assert.deepEqual(readLayers(JSON.stringify(second)), second);
  const workspace = { components: { c: { robot: { links: { l: { ...DEFAULT_LINK, visual } } } } } } as unknown as AssemblyState;
  assert.ok(resolveLayerRef(workspace, ref));
  assert.equal(resolveLayerRef(workspace, { ...ref, signature: visualSignature({ ...visual, meshPath: 'other.glb' }) }), null);
  assert.equal(resolveLayerRef(workspace, { ...ref, index: 1 }), null);
});
