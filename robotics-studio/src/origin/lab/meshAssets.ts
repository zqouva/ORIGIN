// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: load robot collision assets for simulation
// @purpose: resolve workspace mesh files into bounded convex hulls
// @timestamp: 2026-12-06
import * as THREE from 'three';
import { GeometryType, type RobotData, type UrdfVisual } from '@/types';
import type { MeshHull } from './meshHull';

export async function loadRobotMeshHulls(robot: RobotData, assets: Record<string, string>, sourceFile: string | null): Promise<Map<UrdfVisual, MeshHull>> {
  const geometries = Object.values(robot.links).flatMap((link) => [link.collision, ...(link.collisionBodies ?? [])]).filter((shape) => shape?.type === GeometryType.MESH);
  if (!geometries.length) return new Map();
  if (geometries.length > 60) throw new Error('At most 60 mesh collision geometries can be prepared.');
  const [{ createMeshLoader }, { getSourceFileDirectory }, { createMeshHull }] = await Promise.all([
    import('@/core/loaders/meshLoader'), import('@/core/parsers/meshPathUtils'), import('./meshHull'),
  ]);
  const manager = new THREE.LoadingManager();
  const explicitScaleMeshPaths = geometries.filter((shape) => shape.dimensions.x !== 1 || shape.dimensions.y !== 1 || shape.dimensions.z !== 1).map((shape) => shape.meshPath ?? '');
  const loader = createMeshLoader(assets, manager, getSourceFileDirectory(sourceFile), { explicitScaleMeshPaths });
  const hulls = new Map<UrdfVisual, MeshHull>();
  for (const shape of geometries) {
    if (!shape.meshPath || shape.mjcfMesh || shape.submeshName) throw new Error('Collision meshes need a file path; inline MJCF meshes and named submeshes are not yet supported.');
    const object = await new Promise<THREE.Object3D>((resolve, reject) => {
      void loader(shape.meshPath!, manager, (result, error) => result ? resolve(result) : reject(error ?? new Error(`Could not load collision mesh ${shape.meshPath}`)));
    });
    hulls.set(shape, createMeshHull(object, new THREE.Vector3(shape.dimensions.x, shape.dimensions.y, shape.dimensions.z)));
  }
  return hulls;
}

