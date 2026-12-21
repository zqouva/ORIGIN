import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import {splitMeshByPlane} from './splitMesh';

test('clips welded triangles at transformed plane while interpolating UVs',()=>{
  const scene=new THREE.Group(), parent=new THREE.Group(); parent.position.x=2; scene.add(parent);
  const geometry=new THREE.BufferGeometry();
  geometry.setAttribute('position',new THREE.Float32BufferAttribute([-1,0,0,1,0,0,0,1,0],3));
  geometry.setAttribute('uv',new THREE.Float32BufferAttribute([0,0,1,0,.5,1],2)); geometry.setIndex([0,1,2]);
  const mesh=new THREE.Mesh(geometry,new THREE.MeshBasicMaterial());parent.add(mesh);
  const [left,right]=splitMeshByPlane(scene,mesh,'x',2);
  for(const [piece,sign] of [[left,-1],[right,1]] as const) {
    const p=piece.geometry.getAttribute('position'),uv=piece.geometry.getAttribute('uv');
    assert.equal(p.count,3); assert.equal(uv.count,3);
    for(let i=0;i<p.count;i++) { assert.ok(sign*p.getX(i)>=-1e-7); assert.ok(Math.abs(uv.getX(i)-(p.getX(i)+1)/2)<1e-7); }
    assert.equal(piece.material,mesh.material);
  }
  assert.throws(()=>splitMeshByPlane(scene,mesh,'x',20),/does not split/);
});

test('splits closed indexed box preserving bounds, material groups, and ownership',()=>{
  const scene=new THREE.Group(), mesh=new THREE.Mesh(new THREE.BoxGeometry(),Array.from({length:6},()=>new THREE.MeshBasicMaterial())); scene.add(mesh);
  const [left,right]=splitMeshByPlane(scene,mesh,'x',0);
  assert.ok(left.geometry.groups.length>0);assert.ok(right.geometry.groups.length>0);
  assert.ok(left.geometry.boundingBox!.max.x<=0);assert.ok(right.geometry.boundingBox!.min.x>=0);
  assert.notEqual(left.geometry,mesh.geometry); assert.equal(mesh.parent,scene);
  assert.throws(()=>splitMeshByPlane(new THREE.Group(),mesh,'x',0),/not in the scene/);
});

test('rejects oversized cuts before allocating output arrays', () => {
  const scene = new THREE.Group();
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(3), 3));
  geometry.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(2), 2));
  // An index-like attribute is enough to test the allocation guard without a huge fixture.
  const index = new THREE.BufferAttribute(new Uint32Array(3), 1);
  Object.defineProperty(index, 'count', { value: 5_000_001 });
  geometry.setIndex(index);
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial());
  scene.add(mesh);
  assert.throws(() => splitMeshByPlane(scene, mesh, 'x', 0), /too complex/);
});
