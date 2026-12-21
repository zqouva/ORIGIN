/// <reference lib="webworker" />
import { BufferAttribute, BufferGeometry } from 'three';
import { MeshBVH, type MeshBVHOptions } from 'three-mesh-bvh';

interface Request {
  position: Float32Array;
  index: Uint16Array | Uint32Array;
  groups: Array<{ start: number; count: number; materialIndex?: number }>;
}

const scope = self as unknown as DedicatedWorkerGlobalScope;
scope.onmessage = (event: MessageEvent<Request>) => {
  try {
    const { position, index, groups } = event.data;
    const geometry = new BufferGeometry();
    geometry.setAttribute('position', new BufferAttribute(position, 3));
    geometry.setIndex(new BufferAttribute(index, 1));
    for (const group of groups) geometry.addGroup(group.start, group.count, group.materialIndex);
    // Indirect mode keeps the original triangle order and face indices intact.
    const tree = new MeshBVH(geometry, { indirect: true } as MeshBVHOptions & { indirect: boolean });
    const serialized = MeshBVH.serialize(tree, { cloneBuffers: false }) as ReturnType<typeof MeshBVH.serialize> & { indirectBuffer: Uint32Array | Uint16Array | null };
    const transfer: Transferable[] = [...serialized.roots];
    if (serialized.indirectBuffer) transfer.push(serialized.indirectBuffer.buffer as ArrayBuffer);
    if (serialized.index) transfer.push(serialized.index.buffer as ArrayBuffer);
    scope.postMessage({ serialized }, transfer);
  } catch (error) {
    scope.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
};
