import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import {findRigidMeshParts, isolateRigidPart} from './meshParts';

test('isolates a single rigid part with complete nested rest transform', () => {
  const scene = new THREE.Group(); scene.position.set(8, 1, 2);
  const parent = new THREE.Group(); parent.position.set(2, 3, 4); parent.rotation.z = Math.PI / 2; parent.scale.set(2, 2, 2); scene.add(parent);
  const first = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial()); first.name = 'panel'; first.position.x = 1; parent.add(first);
  const second = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial()); second.name = 'panel'; scene.add(second);
  const parts = findRigidMeshParts(scene);
  assert.equal(parts.length, 2); assert.notEqual(parts[0].id, parts[1].id);
  const isolated = isolateRigidPart(scene, first); isolated.updateMatrixWorld(true);
  assert.equal(isolated.children.length, 1);
  const v = new THREE.Vector3().setFromMatrixPosition(isolated.children[0].matrixWorld);
  assert.ok(v.distanceTo(new THREE.Vector3(2, 5, 4)) < 1e-10);
  const axis = new THREE.Vector3(1, 0, 0).transformDirection(isolated.children[0].matrixWorld);
  assert.ok(axis.distanceTo(new THREE.Vector3(0, 1, 0)) < 1e-10);
  assert.throws(() => isolateRigidPart(scene, new THREE.Mesh()), /not in this scene/);
  scene.scale.x = 0;
  assert.throws(() => isolateRigidPart(scene, first), /invalid or singular/);
});

test('rejects skinned, instanced, morphed and empty models rather than silently losing rigging', () => {
  assert.throws(() => findRigidMeshParts(new THREE.Group()), /no rigid mesh/);
  const scene = new THREE.Group(); const inst = new THREE.InstancedMesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial(), 1); scene.add(inst);
  assert.throws(() => findRigidMeshParts(scene), /instanced/);
  scene.remove(inst); const mesh = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial());
  mesh.morphTargetInfluences = [0]; scene.add(mesh);
  assert.throws(() => findRigidMeshParts(scene), /morph-target/);
});
