import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { MeshEditHistory } from './meshEditHistory';

function mesh() { return new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial()); }
test('undo and redo multiple edits and branching safely dispose detached redo', () => {
  const scene = new THREE.Scene(), history = new MeshEditHistory(scene), a = mesh(), b = mesh(), c = mesh(), d = mesh();
  scene.add(a); let disposed = 0; c.geometry.addEventListener('dispose', () => disposed++);
  history.apply({parent: scene, original: a, pieces:[b]}); history.apply({parent: scene, original:b, pieces:[c]});
  assert.equal(history.undo(), b); assert.equal(history.undo(), a); assert.ok(!history.canUndo && history.canRedo);
  assert.equal(history.redo(), b); assert.ok(history.canUndo && history.canRedo);
  history.apply({parent:scene,original:b,pieces:[d]}); assert.equal(disposed,1); assert.ok(!history.canRedo);
  assert.equal(history.undo(), b); assert.equal(history.undo(), a); assert.equal(history.redo(), b); assert.equal(history.redo(), d);
});

test('trimming preserves shared live and retained geometries', () => {
  const scene = new THREE.Scene(), history = new MeshEditHistory(scene, 1), a = mesh(), b = mesh(), c = mesh();
  const sibling = new THREE.Mesh(a.geometry, a.material); scene.add(a, sibling);
  let aDisposed = 0, bDisposed = 0; a.geometry.addEventListener('dispose', () => aDisposed++); b.geometry.addEventListener('dispose', () => bDisposed++);
  history.apply({parent:scene,original:a,pieces:[b]}); history.apply({parent:scene,original:b,pieces:[c]});
  assert.equal(aDisposed,0); assert.equal(bDisposed,0); assert.equal(history.undo(), b); assert.equal(history.undo(), null);
  history.clear(); assert.equal(aDisposed,0); assert.equal(bDisposed,0); // b and sibling are still live
});

test('split edits undo and redo both pieces; limits can discard undo without harming live output', () => {
  const scene = new THREE.Scene(), history = new MeshEditHistory(scene), a=mesh(), b=mesh(), c=mesh(); scene.add(a);
  history.apply({parent:scene,original:a,pieces:[b,c]}); assert.equal(scene.children.length,2);
  assert.equal(history.undo(),a); assert.deepEqual(scene.children,[a]); assert.equal(history.redo(),b); assert.equal(scene.children.length,2);
  const constrained = new MeshEditHistory(scene, 8, 0), d=mesh(); let cDisposed=0; c.geometry.addEventListener('dispose',()=>cDisposed++);
  constrained.apply({parent:scene,original:b,pieces:[d]}); assert.ok(!constrained.canUndo); assert.ok(scene.children.includes(d)); assert.equal(cDisposed,0);
});
