// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: robot collision mesh approximation tests
// @purpose: verify transforms, bounds and rejection of degenerate mesh data
// @timestamp: 2026-12-06
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as THREE from 'three';
import { createMeshHull } from './meshHull';

test('builds a convex 3D collision hull with mesh transforms and scale', () => {
  const root = new THREE.Group(), mesh = new THREE.Mesh(new THREE.BoxGeometry(1, 2, 3));
  mesh.position.set(1, 0, 0); root.add(mesh);
  const result = createMeshHull(root, new THREE.Vector3(2, 1, 1));
  assert.ok(result.indices.length >= 12 && result.vertices.length >= 12);
  const points = Array.from({ length: result.vertices.length / 3 }, (_, i) => ({ x: result.vertices[i * 3] }));
  assert.ok(Math.abs(Math.min(...points.map((point) => point.x + result.center.x)) - 1) < 1e-7);
  assert.ok(Math.abs(Math.max(...points.map((point) => point.x + result.center.x)) - 3) < 1e-7);
});
test('rejects empty, flat and invalid-scale collision meshes', () => {
  assert.throws(() => createMeshHull(new THREE.Group(), new THREE.Vector3(1, 1, 1)), /between 4/);
  const plane = new THREE.Mesh(new THREE.PlaneGeometry(1, 1));
  assert.throws(() => createMeshHull(plane, new THREE.Vector3(1, 1, 1)), /degenerate/);
  assert.throws(() => createMeshHull(plane, new THREE.Vector3(0, 1, 1)), /scale/);
  plane.rotation.x = 0.4; plane.rotation.y = 0.3;
  assert.throws(() => createMeshHull(plane, new THREE.Vector3(1, 1, 1)), /coplanar/);
});
