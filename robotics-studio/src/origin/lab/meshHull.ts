// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: bounded convex mesh conversion for virtual simulation
// @purpose: approximate loaded robot collision meshes with explicit convex hulls
// @timestamp: 2026-12-06
import * as THREE from 'three';
import { ConvexHull } from 'three/addons/math/ConvexHull.js';

export type MeshHull = { vertices: number[]; indices: number[]; center: THREE.Vector3 };
export function createMeshHull(object: THREE.Object3D, scale: THREE.Vector3, maxVertices = 300000): MeshHull {
  if (![scale.x, scale.y, scale.z].every((value) => Number.isFinite(value) && Math.abs(value) >= 1e-6 && Math.abs(value) <= 1e4)) throw new Error('Mesh scale is invalid.');
  object.updateMatrixWorld(true);
  const meshes: THREE.Mesh[] = [];
  let vertexCount = 0;
  object.traverse((child) => {
    if ((child as THREE.SkinnedMesh).isSkinnedMesh || (child as THREE.InstancedMesh).isInstancedMesh) throw new Error('Skinned and instanced collision meshes are not supported.');
    if (!(child as THREE.Mesh).isMesh) return;
    const mesh = child as THREE.Mesh, position = mesh.geometry?.getAttribute('position');
    if (position) { meshes.push(mesh); vertexCount += position.count; }
  });
  if (vertexCount < 4 || vertexCount > maxVertices) throw new Error(`Mesh must contain between 4 and ${maxVertices.toLocaleString()} vertices for convex approximation.`);
  const stride = Math.max(1, Math.ceil(vertexCount / 1200));
  const points: THREE.Vector3[] = [], extremes: (THREE.Vector3 | undefined)[] = Array(6);
  let index = 0;
  for (const mesh of meshes) {
    const attr = mesh.geometry.getAttribute('position');
    for (let i = 0; i < attr.count; i++, index++) {
      const point = new THREE.Vector3().fromBufferAttribute(attr, i).applyMatrix4(mesh.matrixWorld).multiply(scale);
      if (![point.x, point.y, point.z].every(Number.isFinite)) throw new Error('Collision mesh contains invalid coordinates.');
      if (index % stride === 0) points.push(point);
      for (let axis = 0; axis < 3; axis++) {
        const v = point.getComponent(axis), low = extremes[axis * 2], high = extremes[axis * 2 + 1];
        if (!low || v < low.getComponent(axis)) extremes[axis * 2] = point;
        if (!high || v > high.getComponent(axis)) extremes[axis * 2 + 1] = point;
      }
    }
  }
  points.push(...extremes.filter((point): point is THREE.Vector3 => Boolean(point)));
  const extent = new THREE.Box3().setFromPoints(points).getSize(new THREE.Vector3());
  if (Math.min(extent.x, extent.y, extent.z) < 1e-6 || Math.max(extent.x, extent.y, extent.z) > 100) throw new Error('Mesh has degenerate or oversized bounds.');
  const first = points[0];
  const second = points.reduce((best, point) => point.distanceToSquared(first) > best.distanceToSquared(first) ? point : best, first);
  const line = second.clone().sub(first);
  const third = points.reduce((best, point) => point.clone().sub(first).cross(line).lengthSq() > best.clone().sub(first).cross(line).lengthSq() ? point : best, first);
  const normal = third.clone().sub(first).cross(line);
  const farthest = Math.max(...points.map((point) => Math.abs(point.clone().sub(first).dot(normal))));
  if (line.lengthSq() < 1e-12 || normal.lengthSq() < 1e-18 || farthest < 1e-9 * Math.sqrt(normal.lengthSq())) throw new Error('Mesh is coplanar or does not form a 3D hull.');
  let hull: ConvexHull;
  try { hull = new ConvexHull().setFromPoints(points); } catch { throw new Error('Could not build a non-degenerate convex collision hull.'); }
  if (hull.faces.length < 4) throw new Error('Mesh is coplanar or does not form a 3D hull.');
  const pointIndices = new Map<THREE.Vector3, number>(), hullVertices: THREE.Vector3[] = [], vertices: number[] = [], indices: number[] = [];
  for (const face of hull.faces) {
    const faceIndices: number[] = [];
    let edge = face.edge;
    do {
      const point = edge.head().point;
      let idx = pointIndices.get(point);
      if (idx === undefined) { idx = hullVertices.length; pointIndices.set(point, idx); hullVertices.push(point.clone()); vertices.push(point.x, point.y, point.z); }
      faceIndices.push(idx); edge = edge.next;
    } while (edge !== face.edge);
    if (faceIndices.length !== 3) throw new Error('Unsupported convex hull face.');
    indices.push(...faceIndices);
  }
  const center = hullVertices.reduce((sum, vertex) => sum.add(new THREE.Vector3(vertex.x, vertex.y, vertex.z)), new THREE.Vector3()).multiplyScalar(1 / hullVertices.length);
  for (const vertex of hullVertices) { vertex.x -= center.x; vertex.y -= center.y; vertex.z -= center.z; }
  for (let i = 0; i < vertices.length; i += 3) { vertices[i] -= center.x; vertices[i + 1] -= center.y; vertices[i + 2] -= center.z; }
  return { vertices, indices, center };
}
