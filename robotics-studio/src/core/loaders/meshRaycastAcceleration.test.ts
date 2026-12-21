import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { MeshBVH, type MeshBVHOptions } from 'three-mesh-bvh';
import { enableStaticMeshRaycastAcceleration } from './meshRaycastAcceleration';

test('background trees preserve exact picks and fall back when geometry changes', async () => {
  const originalWorker = globalThis.Worker;
  class FakeWorker {
    onmessage: ((event: { data: unknown }) => void) | null = null;
    onerror = null;
    onmessageerror = null;
    postMessage(payload: { position: Float32Array; index: Uint16Array | Uint32Array; groups: THREE.BufferGeometry['groups'] }) {
      const copy = new THREE.BufferGeometry();
      copy.setAttribute('position', new THREE.BufferAttribute(payload.position, 3));
      copy.setIndex(new THREE.BufferAttribute(payload.index, 1));
      payload.groups.forEach((group) => copy.addGroup(group.start, group.count, group.materialIndex));
      const tree = new MeshBVH(copy, { indirect: true } as MeshBVHOptions & { indirect: boolean });
      setTimeout(() => this.onmessage?.({ data: { serialized: MeshBVH.serialize(tree) } }), 0);
    }
    terminate() {}
  }
  Object.defineProperty(globalThis, 'Worker', { configurable: true, writable: true, value: FakeWorker });
  try {
    const geometry = new THREE.PlaneGeometry(2, 2, 100, 100);
    const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
    mesh.updateMatrixWorld(true);
    const ray = new THREE.Raycaster(new THREE.Vector3(0.13, 0.27, 4), new THREE.Vector3(0, 0, -1));
    const original = ray.intersectObject(mesh).map((hit) => [hit.faceIndex, hit.face?.materialIndex, hit.distance]);
    const indexBefore = Array.from(geometry.index!.array);
    enableStaticMeshRaycastAcceleration(mesh);
    for (let i = 0; i < 50 && !geometry.boundsTree; i++) await new Promise((resolve) => setTimeout(resolve, 2));
    assert.ok(geometry.boundsTree);
    assert.deepEqual(Array.from(geometry.index!.array), indexBefore);
    assert.deepEqual(ray.intersectObject(mesh).map((hit) => [hit.faceIndex, hit.face?.materialIndex, hit.distance]), original);
    geometry.attributes.position.needsUpdate = true;
    assert.deepEqual(ray.intersectObject(mesh).map((hit) => [hit.faceIndex, hit.face?.materialIndex, hit.distance]), original);
    assert.equal(geometry.boundsTree, undefined);
    geometry.dispose();
    mesh.material.dispose();

    // Results arriving after an edit or disposal must not attach a stale tree.
    const edited = new THREE.PlaneGeometry(2, 2, 100, 100);
    const disposed = new THREE.PlaneGeometry(2, 2, 100, 100);
    const editedMesh = new THREE.Mesh(edited, new THREE.MeshBasicMaterial());
    const disposedMesh = new THREE.Mesh(disposed, new THREE.MeshBasicMaterial());
    enableStaticMeshRaycastAcceleration(editedMesh);
    enableStaticMeshRaycastAcceleration(disposedMesh);
    edited.attributes.position.needsUpdate = true;
    disposed.dispose();
    await new Promise((resolve) => setTimeout(resolve, 20));
    assert.equal(edited.boundsTree, undefined);
    assert.equal(disposed.boundsTree, undefined);
    edited.dispose();
    editedMesh.material.dispose();
    disposedMesh.material.dispose();
  } finally {
    Object.defineProperty(globalThis, 'Worker', { configurable: true, writable: true, value: originalWorker });
  }
});


test('leaves grouped multi-material geometry on the native picker', () => {
  const geometry = new THREE.BoxGeometry(2, 2, 2, 35, 35, 35);
  const materials = Array.from({ length: 6 }, () => new THREE.MeshBasicMaterial());
  const mesh = new THREE.Mesh(geometry, materials);
  enableStaticMeshRaycastAcceleration(mesh);
  assert.equal(mesh.raycast, THREE.Mesh.prototype.raycast);
  geometry.dispose();
  materials.forEach((material) => material.dispose());
});
