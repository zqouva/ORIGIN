import * as THREE from 'three';

/** A rigid, renderable mesh node in a loaded GLB scene. This is not a bone. */
export interface RigidMeshPart { id: string; label: string; mesh: THREE.Mesh }

/** Discover independent rigid mesh objects, including nested and duplicate names.
 * Skinned, morph-target and instanced meshes need a different conversion path;
 * reject them rather than producing a misleading rigid part. */
export function findRigidMeshParts(scene: THREE.Object3D): RigidMeshPart[] {
  const parts: RigidMeshPart[] = [];
  scene.traverse(object => {
    if (!(object as THREE.Mesh).isMesh) return;
    const mesh = object as THREE.Mesh;
    if ((mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh ||
        (mesh.morphTargetInfluences?.length ?? 0) > 0 || Object.keys(mesh.geometry.morphAttributes ?? {}).length > 0) {
      throw new Error('This GLB contains skinned, instanced or morph-target meshes. Rigid part extraction does not support them yet.');
    }
    if (!mesh.geometry.getAttribute('position')) throw new Error('A mesh has no vertex positions.');
    parts.push({id: mesh.uuid, label: mesh.name || `Unnamed mesh ${parts.length + 1}`, mesh});
  });
  if (!parts.length) throw new Error('The GLB contains no rigid mesh parts.');
  return parts;
}

/** Create a one-mesh scene with its complete scene-relative rest transform.
 * Only the chosen mesh is exported; ancestors and sibling parts are excluded. */
export function isolateRigidPart(scene: THREE.Object3D, mesh: THREE.Mesh): THREE.Group {
  let parent: THREE.Object3D | null = mesh;
  while (parent && parent !== scene) parent = parent.parent;
  if (parent !== scene) throw new Error('The selected mesh is not in this scene.');
  scene.updateWorldMatrix(true, true);
  const determinant = scene.matrixWorld.determinant();
  if (!Number.isFinite(determinant) || Math.abs(determinant) < 1e-12 || !mesh.matrixWorld.elements.every(Number.isFinite)) {
    throw new Error('The selected mesh has an invalid or singular scene transform.');
  }
  const relative = new THREE.Matrix4().copy(scene.matrixWorld).invert().multiply(mesh.matrixWorld);
  const clone = mesh.clone(false);
  clone.matrixAutoUpdate = false;
  clone.matrix.copy(relative);
  clone.matrixWorldNeedsUpdate = true;
  const group = new THREE.Group();
  group.name = 'ORIGIN rigid mesh part';
  group.add(clone);
  return group;
}
