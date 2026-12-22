import * as THREE from 'three';
import { isPaintMaterial, isPaintTexture } from './texturePaint';

export type MeshEdit = { parent: THREE.Object3D; original: THREE.Mesh; pieces: THREE.Mesh[] };

/** Bounded inspector-only undo/redo. Never disposes geometry referenced by the scene or retained history. */
export class MeshEditHistory {
  private done: MeshEdit[] = [];
  private undone: MeshEdit[] = [];
  constructor(readonly scene: THREE.Object3D, private readonly maxSteps = 8, private readonly maxBytes = 256 * 1024 * 1024) {}
  get canUndo() { return this.done.length > 0; }
  get canRedo() { return this.undone.length > 0; }

  apply(edit: MeshEdit): void {
    if (edit.original.parent !== edit.parent || !edit.pieces.length || edit.pieces.some(piece => piece.parent)) throw new Error('The mesh changed before the edit could be applied.');
    const discarded = this.undone; this.undone = [];
    edit.parent.remove(edit.original); edit.pieces.forEach(piece => edit.parent.add(piece));
    this.done.push(edit);
    while (this.done.length && (this.done.length > this.maxSteps || this.retainedBytes() > this.maxBytes)) discarded.push(this.done.shift()!);
    this.release(discarded);
  }

  undo(): THREE.Mesh | null {
    const edit = this.done.at(-1);
    if (!edit) return null;
    if (edit.original.parent || edit.pieces.some(piece => piece.parent !== edit.parent)) throw new Error('The mesh changed and cannot be undone safely.');
    this.done.pop(); edit.pieces.forEach(piece => edit.parent.remove(piece)); edit.parent.add(edit.original); this.undone.push(edit);
    return edit.original;
  }

  redo(): THREE.Mesh | null {
    const edit = this.undone.at(-1);
    if (!edit) return null;
    if (edit.original.parent !== edit.parent || edit.pieces.some(piece => piece.parent)) throw new Error('The mesh changed and cannot be redone safely.');
    this.undone.pop(); edit.parent.remove(edit.original); edit.pieces.forEach(piece => edit.parent.add(piece)); this.done.push(edit);
    return edit.pieces[0];
  }

  clear(): void {
    const discarded = [...this.done, ...this.undone]; this.done = []; this.undone = []; this.release(discarded);
  }

  private retainedBytes(): number {
    const geometries = new Set<THREE.BufferGeometry>();
    for (const edit of [...this.done, ...this.undone]) for (const mesh of [edit.original, ...edit.pieces]) geometries.add(mesh.geometry);
    let bytes = 0;
    for (const geometry of geometries) {
      if (geometry.index) bytes += geometry.index.array.byteLength;
      for (const attribute of Object.values(geometry.attributes)) bytes += attribute instanceof THREE.InterleavedBufferAttribute ? attribute.data.array.byteLength : attribute.array.byteLength;
    }
    const textures = new Set<THREE.Texture>();
    for (const edit of [...this.done, ...this.undone]) for (const mesh of [edit.original, ...edit.pieces]) for (const material of materialList(mesh)) {
      for (const texture of materialTextures(material)) if (isPaintTexture(texture)) textures.add(texture);
    }
    for (const texture of textures) { const image = texture.image as {width?: number; height?: number} | undefined; bytes += (image?.width ?? 0) * (image?.height ?? 0) * 4; }
    return bytes;
  }

  private release(discarded: MeshEdit[]): void {
    const protectedGeometries = new Set<THREE.BufferGeometry>(), protectedMaterials = new Set<THREE.Material>(), protectedTextures = new Set<THREE.Texture>();
    const protect = (mesh: THREE.Mesh) => {
      if (mesh.geometry instanceof THREE.BufferGeometry) protectedGeometries.add(mesh.geometry);
      for (const material of materialList(mesh)) { protectedMaterials.add(material); for (const texture of materialTextures(material)) protectedTextures.add(texture); }
    };
    this.scene.traverse(object => protect(object as THREE.Mesh));
    for (const edit of [...this.done, ...this.undone]) for (const mesh of [edit.original, ...edit.pieces]) protect(mesh);
    const released = new Set<THREE.BufferGeometry>(), releasedMaterials = new Set<THREE.Material>(), releasedTextures = new Set<THREE.Texture>();
    for (const edit of discarded) for (const mesh of [edit.original, ...edit.pieces]) {
      if (!protectedGeometries.has(mesh.geometry) && !released.has(mesh.geometry)) { released.add(mesh.geometry); mesh.geometry.dispose(); }
      for (const material of materialList(mesh)) {
        for (const texture of materialTextures(material)) if (isPaintTexture(texture) && !protectedTextures.has(texture) && !releasedTextures.has(texture)) { releasedTextures.add(texture); texture.dispose(); }
        if (isPaintMaterial(material) && !protectedMaterials.has(material) && !releasedMaterials.has(material)) { releasedMaterials.add(material); material.dispose(); }
      }
    }
  }
}

function materialList(mesh: THREE.Mesh): THREE.Material[] {
  return Array.isArray(mesh.material) ? mesh.material : mesh.material instanceof THREE.Material ? [mesh.material] : [];
}
function materialTextures(material: THREE.Material): THREE.Texture[] {
  return Object.values(material).filter((value): value is THREE.Texture => value instanceof THREE.Texture);
}
