import * as THREE from 'three';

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
    return bytes;
  }

  private release(discarded: MeshEdit[]): void {
    const protectedGeometries = new Set<THREE.BufferGeometry>();
    this.scene.traverse(object => {
      const geometry = (object as THREE.Mesh).geometry;
      if (geometry instanceof THREE.BufferGeometry) protectedGeometries.add(geometry);
    });
    for (const edit of [...this.done, ...this.undone]) for (const mesh of [edit.original, ...edit.pieces]) protectedGeometries.add(mesh.geometry);
    const released = new Set<THREE.BufferGeometry>();
    for (const edit of discarded) for (const mesh of [edit.original, ...edit.pieces]) {
      if (!protectedGeometries.has(mesh.geometry) && !released.has(mesh.geometry)) { released.add(mesh.geometry); mesh.geometry.dispose(); }
    }
  }
}
