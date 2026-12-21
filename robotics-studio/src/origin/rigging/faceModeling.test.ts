import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { facesInBrush, splitSelectedFaces } from './faceModeling';

test('split preserves all triangles, material groups, attributes and transforms', () => {
  const geometry = new THREE.BoxGeometry(2, 2, 2);
  const mesh = new THREE.Mesh(geometry, Array.from({ length: 6 }, () => new THREE.MeshBasicMaterial()));
  mesh.position.set(1, 2, 3);
  const [chosen, rest] = splitSelectedFaces(mesh, new Set([0, 1, 6, 7]));
  assert.equal(chosen.geometry.index?.count, 12); assert.equal(rest.geometry.index?.count, 24);
  assert.deepEqual(chosen.geometry.groups.map((group) => group.materialIndex), [0, 3]);
  assert.deepEqual(chosen.position.toArray(), mesh.position.toArray());
  for (const part of [chosen, rest]) {
    assert.ok(part.geometry.getAttribute('uv')); assert.ok(part.geometry.getAttribute('normal'));
    assert.deepEqual(part.material, mesh.material); assert.notEqual(part.geometry, mesh.geometry);
  }
  assert.equal(geometry.index?.count, 36);
  assert.throws(() => splitSelectedFaces(mesh, new Set()), /Select some/);
  assert.throws(() => splitSelectedFaces(mesh, new Set([100])), /invalid face/);
});

test('world-space brush honors transforms and always retains hit face', () => {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2, 2, 2), new THREE.MeshBasicMaterial());
  mesh.position.set(4, 0, 0); mesh.scale.set(2, 1, 1);
  const faces = facesInBrush(mesh, new THREE.Vector3(4, 0, 0), .6, 0);
  assert.ok(faces.includes(0)); assert.ok(faces.length < 8);
  assert.throws(() => facesInBrush(mesh, new THREE.Vector3(), 0, 0), /radius/);
});

test('moving selected faces affects shared vertices without mutating the original', async () => {
  const { moveSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(2, 2, 1, 1), mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  const before = Array.from(geometry.getAttribute('position').array);
  const edited = moveSelectedFaces(mesh, new Set([0]), new THREE.Vector3(0, 0, 0.25));
  const positions = edited.geometry.getAttribute('position');
  assert.deepEqual(Array.from(geometry.getAttribute('position').array), before);
  assert.equal(Array.from({ length: positions.count }, (_, i) => positions.getZ(i)).filter((z) => z === 0.25).length, 3);
  assert.ok(edited.geometry.getAttribute('uv')); assert.ok(edited.geometry.getAttribute('normal'));
  assert.throws(() => moveSelectedFaces(mesh, new Set([0]), new THREE.Vector3()), /nonzero/);
});

test('grow and shrink selection use Inca-style shared vertex adjacency', async () => {
  const { resizeFaceSelection } = await import('./faceModeling');
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(3, 1, 3, 1), new THREE.MeshBasicMaterial());
  const one = new Set([0]);
  const grown = resizeFaceSelection(mesh, one, false);
  assert.ok(grown.has(0)); assert.ok(grown.size > 1); assert.ok(grown.size < 6);
  const all = new Set([0, 1, 2, 3, 4, 5]);
  assert.deepEqual(resizeFaceSelection(mesh, all, true), all);
  assert.equal(resizeFaceSelection(mesh, one, true).size, 0);
  assert.throws(() => resizeFaceSelection(mesh, new Set([99]), false), /invalid face/);
});

test('Humanoit topology smooths selected vertices without modifying source or UVs', async () => {
  const { smoothSelectedFaces } = await import('./faceModeling');
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2, 2, 2), new THREE.MeshBasicMaterial());
  const position = mesh.geometry.getAttribute('position') as THREE.BufferAttribute;
  position.setZ(4, 1);
  const original = Array.from(position.array), uv = Array.from(mesh.geometry.getAttribute('uv').array);
  const touched = new Set<number>();
  for (let f = 0; f < mesh.geometry.index!.count / 3; f++) if ([0,1,2].some(c => mesh.geometry.index!.getX(f * 3 + c) === 4)) touched.add(f);
  const result = smoothSelectedFaces(mesh, touched, .5);
  assert.ok(result.geometry.getAttribute('position').getZ(4) < 1);
  assert.deepEqual(Array.from(position.array), original);
  assert.deepEqual(Array.from(result.geometry.getAttribute('uv').array), uv);
  assert.throws(() => smoothSelectedFaces(mesh, touched, 2), /strength/);
});

test('Inca-style region extrusion makes one cap and only boundary walls', async () => {
  const { extrudeSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(2, 2, 1, 1);
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  const originalPositions = Array.from(geometry.getAttribute('position').array);
  const result = extrudeSelectedFaces(mesh, new Set([0, 1]), .5);
  assert.equal(result.geometry.index?.count, 30); // two cap triangles and four quad walls
  assert.deepEqual(Array.from(geometry.getAttribute('position').array), originalPositions);
  assert.equal(result.geometry.getAttribute('position').count, 8);
  for (let i = 4; i < 8; i++) assert.equal(result.geometry.getAttribute('position').getZ(i), .5);
  assert.ok(result.geometry.getAttribute('uv'));
  assert.equal(result.geometry.getAttribute('normal').count, 8);
  assert.throws(() => extrudeSelectedFaces(mesh, new Set([0]), 0), /nonzero/);
  assert.throws(() => extrudeSelectedFaces(mesh, new Set([0]), 1e300), /invalid positions/);
  assert.throws(() => extrudeSelectedFaces(mesh, new Set([5]), 1), /invalid face/);
});

test('extrusion preserves material groups and rejects inconsistent selected edges', async () => {
  const { extrudeSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(2, 2, 1, 1);
  geometry.clearGroups(); geometry.addGroup(0, 3, 0); geometry.addGroup(3, 3, 1);
  const mesh = new THREE.Mesh(geometry, [new THREE.MeshBasicMaterial(), new THREE.MeshBasicMaterial()]);
  const result = extrudeSelectedFaces(mesh, new Set([0]), 1);
  assert.equal(result.geometry.index?.count, 24);
  assert.equal(result.geometry.groups.reduce((sum, group) => sum + group.count, 0), 24);
  assert.deepEqual(result.geometry.groups.map(group => group.materialIndex), [0, 1, 0]);
  const invalid = geometry.clone(); invalid.setIndex([0, 1, 2, 0, 1, 3]);
  assert.throws(() => extrudeSelectedFaces(new THREE.Mesh(invalid, mesh.material), new Set([0, 1]), 1), /inconsistent edges/);
});

test('Inca linear subdivision creates six triangles with interpolated UVs and groups', async () => {
  const { subdivideMesh } = await import('./faceModeling');
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0,0,0, 2,0,0, 0,2,0], 3));
  geometry.setAttribute('uv', new THREE.Float32BufferAttribute([0,0, 1,0, 0,1], 2));
  geometry.setIndex([0,1,2]); geometry.addGroup(0,3,0);
  const mesh = new THREE.Mesh(geometry, [new THREE.MeshBasicMaterial()]);
  const result = subdivideMesh(mesh, false), position = result.geometry.getAttribute('position'), uv = result.geometry.getAttribute('uv');
  assert.equal(result.geometry.index?.count, 18); assert.equal(position.count, 7);
  assert.deepEqual(result.geometry.groups.map(g => [g.start, g.count, g.materialIndex]), [[0,18,0]]);
  assert.deepEqual([position.getX(3), position.getY(3)], [1, 0]);
  assert.ok(Math.abs(position.getX(6) - 2/3) < 1e-6); assert.ok(Math.abs(uv.getY(6) - 1/3) < 1e-6);
  assert.deepEqual(Array.from(geometry.getAttribute('position').array), [0,0,0,2,0,0,0,2,0]);
  assert.equal(geometry.index?.count, 3);
});

test('Inca smooth subdivision applies boundary and interior edge rules', async () => {
  const { subdivideMesh } = await import('./faceModeling');
  const triangle = new THREE.BufferGeometry();
  triangle.setAttribute('position', new THREE.Float32BufferAttribute([0,0,0, 2,0,0, 0,2,0], 3)); triangle.setIndex([0,1,2]);
  const smooth = subdivideMesh(new THREE.Mesh(triangle, new THREE.MeshBasicMaterial()), true).geometry.getAttribute('position');
  assert.deepEqual([smooth.getX(0), smooth.getY(0)], [.25, .25]);
  assert.deepEqual([smooth.getX(3), smooth.getY(3)], [1, 0]);
  // Two triangles share edge (0,1): interior edge point averages endpoints and both face centers.
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0,0,0, 2,0,0, 0,2,0, 0,0,2], 3)); geometry.setIndex([0,1,2, 1,0,3]);
  const result = subdivideMesh(new THREE.Mesh(geometry, new THREE.MeshBasicMaterial()), true);
  const p = result.geometry.getAttribute('position');
  assert.ok(Math.abs(p.getX(4) - 5/6) < 1e-6); assert.ok(Math.abs(p.getY(4) - 1/6) < 1e-6); assert.ok(Math.abs(p.getZ(4) - 1/6) < 1e-6);
  assert.equal(result.geometry.index?.count, 36);
});

test('subdivision rejects unsupported attributes and invalid topology', async () => {
  const { subdivideMesh } = await import('./faceModeling');
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0,0,0, 1,0,0, 0,1,0], 3)); geometry.setIndex([0,0,2]);
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  assert.throws(() => subdivideMesh(mesh, false), /degenerate/);
  geometry.setIndex([0,1,2]); geometry.setAttribute('tangent', new THREE.Float32BufferAttribute(new Float32Array(12),4));
  assert.throws(() => subdivideMesh(mesh, true), /tangent/);
});

test('smooth subdivision uses the Inca interior vertex formula', async () => {
  const { subdivideMesh } = await import('./faceModeling');
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0,0,1, 1,0,0, 0,1,0, -1,0,0, 0,-1,0], 3));
  geometry.setIndex([0,1,2, 0,2,3, 0,3,4, 0,4,1]);
  const result = subdivideMesh(new THREE.Mesh(geometry, new THREE.MeshBasicMaterial()), true);
  assert.ok(Math.abs(result.geometry.getAttribute('position').getZ(0) - 7/12) < 1e-6);
});

test('Inca poke splits selected triangles around UV-interpolated centers and retains materials', async () => {
  const { pokeSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(2, 2, 1, 1);
  geometry.clearGroups(); geometry.addGroup(0, 3, 0); geometry.addGroup(3, 3, 1);
  const mesh = new THREE.Mesh(geometry, [new THREE.MeshBasicMaterial(), new THREE.MeshBasicMaterial()]);
  const result = pokeSelectedFaces(mesh, new Set([0])), index = result.geometry.index!;
  assert.equal(index.count, 12); assert.equal(result.geometry.getAttribute('position').count, 5);
  assert.deepEqual(result.geometry.groups.map(group => [group.start, group.count, group.materialIndex]), [[0, 9, 0], [9, 3, 1]]);
  const oldIndex = geometry.index!, originalUv = geometry.getAttribute('uv'), uv = result.geometry.getAttribute('uv');
  assert.ok(Math.abs(uv.getX(4) - [0,1,2].reduce((sum,i) => sum + originalUv.getX(oldIndex.getX(i)), 0) / 3) < 1e-6);
  assert.deepEqual(Array.from(index.array).slice(0, 9), [oldIndex.getX(0), oldIndex.getX(1), 4, oldIndex.getX(1), oldIndex.getX(2), 4, oldIndex.getX(2), oldIndex.getX(0), 4]);
  assert.equal(geometry.index?.count, 6);
  assert.throws(() => pokeSelectedFaces(mesh, new Set([2])), /invalid face/);
});

test('Inca reverse flips only selected winding without moving UVs or changing the original', async () => {
  const { reverseSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(2, 2, 1, 1), mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  const before = Array.from(geometry.index!.array), uv = Array.from(geometry.getAttribute('uv').array);
  const result = reverseSelectedFaces(mesh, new Set([1]));
  assert.deepEqual(Array.from(result.geometry.index!.array), [...before.slice(0,3), before[5],before[4],before[3]]);
  assert.deepEqual(Array.from(geometry.index!.array), before); assert.deepEqual(Array.from(result.geometry.getAttribute('uv').array), uv);
  assert.throws(() => reverseSelectedFaces(mesh, new Set()), /Select faces/);
  assert.throws(() => reverseSelectedFaces(mesh, new Set([-1])), /invalid face/);
});

test('poke and reverse safely reject tangent-bearing meshes', async () => {
  const { pokeSelectedFaces, reverseSelectedFaces } = await import('./faceModeling');
  const geometry = new THREE.PlaneGeometry(); geometry.setAttribute('tangent', new THREE.BufferAttribute(new Float32Array(geometry.getAttribute('position').count * 4), 4));
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  assert.throws(() => pokeSelectedFaces(mesh, new Set([0])), /tangent/);
  assert.throws(() => reverseSelectedFaces(mesh, new Set([0])), /tangent/);
});

test('connected brush follows indexed edges but does not select a disconnected surface behind', () => {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([
    0,0,0, 1,0,0, 0,1,0, 1,1,0,
    0,0,-.01, 1,0,-.01, 0,1,-.01, 1,1,-.01,
  ], 3));
  geometry.setIndex([0,1,2, 1,3,2, 4,5,6, 5,7,6]);
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  assert.deepEqual(facesInBrush(mesh, new THREE.Vector3(.5,.5,0), 2, 0), [0,1,2,3]);
  assert.deepEqual(facesInBrush(mesh, new THREE.Vector3(.5,.5,0), 2, 0, true), [0,1]);
  assert.deepEqual(facesInBrush(mesh, new THREE.Vector3(.5,.5,0), 2, 2, true), [2,3]);
  assert.throws(() => facesInBrush(mesh, new THREE.Vector3(), 1, 99, true), /valid face/);
});

test('connected brush does not weld seams or connect triangles that only share a vertex', () => {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0,0,0, 1,0,0, 0,1,0, -1,0,0, 0,-1,0], 3));
  geometry.setIndex([0,1,2, 0,3,4]);
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  assert.deepEqual(facesInBrush(mesh, new THREE.Vector3(), 2, 0, true), [0]);
});
