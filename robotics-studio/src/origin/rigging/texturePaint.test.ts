import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { paintSelectedTexture, paintTextureStroke } from './texturePaint';

function paintable(): THREE.Mesh {
  const texture = new THREE.Texture({width:16,height:16}); texture.flipY = false;
  return new THREE.Mesh(new THREE.PlaneGeometry(), new THREE.MeshStandardMaterial({map:texture}));
}

test('texture paint rejects invalid values, selections and incompatible maps before mutating source', () => {
  const mesh = paintable(), material = mesh.material as THREE.MeshStandardMaterial, map = material.map;
  assert.throws(() => paintSelectedTexture(mesh, new Set(), '#ff0000', 1), /Select between/);
  assert.throws(() => paintSelectedTexture(mesh, new Set([2]), '#ff0000', 1), /invalid face/);
  assert.throws(() => paintSelectedTexture(mesh, new Set([0]), '#f00', 1), /valid color/);
  assert.throws(() => paintSelectedTexture(mesh, new Set([0]), '#ff0000', 0), /valid color/);
  assert.throws(() => paintTextureStroke(mesh, [], '#ff0000', 1, 12), /between 1 and 512/);
  assert.throws(() => paintTextureStroke(mesh, [{u:.5,v:.5}], '#ff0000', 1, 0), /radius/);
  assert.throws(() => paintTextureStroke(mesh, [{u:2,v:.5}], '#ff0000', 1, 12), /outside/);
  map!.offset.x = .5;
  assert.throws(() => paintTextureStroke(mesh, [{u:.5,v:.5}], '#ff0000', 1, 12), /untransformed/);
  assert.equal(material.map, map); assert.equal(mesh.material, material);
});

test('texture fill refuses out-of-range UVs and multi-material meshes', () => {
  const mesh = paintable();
  const uv = mesh.geometry.getAttribute('uv') as THREE.BufferAttribute; uv.setX(0, 2);
  assert.throws(() => paintSelectedTexture(mesh, new Set([0]), '#ff0000', 1), /UVs outside/);
  mesh.material = [mesh.material as THREE.Material];
  assert.throws(() => paintSelectedTexture(mesh, new Set([0]), '#ff0000', 1), /one material/);
});
