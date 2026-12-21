import * as THREE from 'three';
import { acceleratedRaycast, MeshBVH } from 'three-mesh-bvh';

const MIN_TRIANGLES = 5_000;
const MAX_COPY_BYTES = 32 * 1024 * 1024;

type SerializedTree = ReturnType<typeof MeshBVH.serialize>;
type GeometrySnapshot = {
  position: THREE.BufferAttribute;
  index: THREE.BufferAttribute;
  positionVersion: number;
  indexVersion: number;
  groups: string;
  disposed: boolean;
};
type Job = { geometry: THREE.BufferGeometry; snapshot: GeometrySnapshot };
const snapshots = new WeakMap<THREE.BufferGeometry, GeometrySnapshot>();
const jobs: Job[] = [];
let worker: Worker | null = null;
let unavailable = false;
let active: Job | null = null;

function groupsKey(geometry: THREE.BufferGeometry): string {
  return geometry.groups.map((group) => `${group.start}:${group.count}:${group.materialIndex ?? 0}`).join('|');
}

function isCurrent(geometry: THREE.BufferGeometry, snapshot: GeometrySnapshot): boolean {
  return !snapshot.disposed && geometry.getAttribute('position') === snapshot.position
    && geometry.index === snapshot.index && snapshot.position.version === snapshot.positionVersion
    && snapshot.index.version === snapshot.indexVersion && geometry.drawRange.start === 0
    && !Number.isFinite(geometry.drawRange.count) && Object.keys(geometry.morphAttributes).length === 0
    && groupsKey(geometry) === snapshot.groups;
}

// Never use a stale tree after a mesh edit; the built-in picker remains the fallback.
export function raycastWithOptionalTree(this: THREE.Mesh, raycaster: THREE.Raycaster, hits: THREE.Intersection[]): void {
  const snapshot = snapshots.get(this.geometry);
  if (snapshot && !Array.isArray(this.material) && isCurrent(this.geometry, snapshot) && this.geometry.boundsTree) {
    acceleratedRaycast.call(this, raycaster, hits);
  } else {
    if (this.geometry.boundsTree && snapshot && !isCurrent(this.geometry, snapshot)) this.geometry.boundsTree = undefined;
    THREE.Mesh.prototype.raycast.call(this, raycaster, hits);
  }
}

function failWorker(): void {
  worker?.terminate();
  worker = null;
  unavailable = true;
  active = null;
  jobs.length = 0;
}

function runNext(): void {
  if (active || unavailable || typeof Worker === 'undefined') return;
  while (jobs.length && !isCurrent(jobs[0].geometry, jobs[0].snapshot)) jobs.shift();
  const job = jobs.shift();
  if (!job) return;
  try {
    if (!worker) {
      worker = new Worker(new URL('./workers/meshRaycast.worker.ts', import.meta.url), { type: 'module' });
      worker.onerror = failWorker;
      worker.onmessageerror = failWorker;
      worker.onmessage = (event: MessageEvent<{ serialized?: SerializedTree; error?: string }>) => {
        const finished = active;
        active = null;
        if (finished && event.data.serialized && isCurrent(finished.geometry, finished.snapshot)) {
          try {
            finished.geometry.boundsTree = MeshBVH.deserialize(event.data.serialized, finished.geometry, { setIndex: false });
          } catch (error) {
            console.warn('[Mesh picking] Could not install acceleration tree:', error);
          }
        }
        runNext();
      };
    }
    active = job;
    // Transfer copies so the renderer can keep using the original geometry.
    const position = (job.snapshot.position.array as Float32Array).slice();
    const index = (job.snapshot.index.array as Uint16Array | Uint32Array).slice();
    worker.postMessage({ position, index, groups: job.geometry.groups }, [position.buffer, index.buffer]);
  } catch (error) {
    console.warn('[Mesh picking] Acceleration unavailable:', error);
    failWorker();
  }
}

export function enableStaticMeshRaycastAcceleration(mesh: THREE.Mesh): void {
  const geometry = mesh.geometry;
  const position = geometry?.getAttribute('position');
  const index = geometry?.index;
  if (typeof Worker === 'undefined' || unavailable || !geometry || (mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh
    || mesh.raycast !== THREE.Mesh.prototype.raycast || Array.isArray(mesh.material) || geometry.groups.length > 0 || !position
    || !(position instanceof THREE.BufferAttribute) || !(position.array instanceof Float32Array)
    || position.itemSize !== 3 || !index || !(index.array instanceof Uint16Array || index.array instanceof Uint32Array)
    || index.count < MIN_TRIANGLES * 3 || index.count % 3 !== 0
    || Object.keys(geometry.morphAttributes).length > 0 || geometry.drawRange.start !== 0
    || Number.isFinite(geometry.drawRange.count)
    || position.array.byteLength + index.array.byteLength > MAX_COPY_BYTES) return;
  if (geometry.boundsTree && !snapshots.has(geometry)) return;
  mesh.raycast = raycastWithOptionalTree;
  if (snapshots.has(geometry)) return;
  const snapshot: GeometrySnapshot = { position, index, positionVersion: position.version, indexVersion: index.version, groups: groupsKey(geometry), disposed: false };
  snapshots.set(geometry, snapshot);
  geometry.addEventListener('dispose', () => { snapshot.disposed = true; geometry.boundsTree = undefined; });
  jobs.push({ geometry, snapshot });
  runNext();
}
