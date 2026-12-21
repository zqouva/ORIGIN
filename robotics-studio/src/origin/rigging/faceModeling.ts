import * as THREE from 'three';
import { topology } from '../../../third_party/humanoit/mesh.js';

const MAX_FACES = 1_000_000;

function validateMesh(mesh: THREE.Mesh): { geometry: THREE.BufferGeometry; count: number } {
  const geometry = mesh.geometry;
  const position = geometry.getAttribute('position');
  if ((mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh || Object.keys(geometry.morphAttributes).length) throw new Error('Only rigid meshes without morph targets can be edited.');
  if (!position || !(position instanceof THREE.BufferAttribute) || position.itemSize !== 3) throw new Error('A non-interleaved position attribute is required.');
  if (geometry.drawRange.start !== 0 || Number.isFinite(geometry.drawRange.count)) throw new Error('Restricted draw ranges are not supported.');
  if (Object.values(geometry.attributes).some((attribute) => !(attribute instanceof THREE.BufferAttribute) || attribute.count !== position.count)) throw new Error('Interleaved or mismatched vertex attributes are not supported.');
  const count = geometry.index?.count ?? position.count;
  if (count % 3 || count / 3 > MAX_FACES) throw new Error('Only triangle meshes with at most one million faces are supported.');
  if (geometry.groups.length > 1024) throw new Error('Too many material groups.');
  let end = 0;
  for (const group of geometry.groups) {
    if (group.start % 3 || group.count % 3 || group.start < end || group.start + group.count > count) throw new Error('Unsupported or overlapping material groups.');
    if (Array.isArray(mesh.material) && (group.start !== end || (group.materialIndex ?? 0) >= mesh.material.length)) throw new Error('Incomplete material groups are not supported.');
    end = group.start + group.count;
  }
  if (Array.isArray(mesh.material) && (!geometry.groups.length || end !== count)) throw new Error('Incomplete material groups are not supported.');
  return { geometry, count };
}

/** Select triangle centroids within a world-space sphere. This is a volume brush, not an occlusion-aware surface brush. */
export function facesInBrush(mesh: THREE.Mesh, point: THREE.Vector3, radius: number, hitFace: number, connected = false): number[] {
  const { geometry, count } = validateMesh(mesh);
  if (!Number.isFinite(radius) || radius <= 0 || radius > 10) throw new Error('Brush radius must be between 0 and 10 scene units.');
  if (!Number.isInteger(hitFace) || hitFace < 0 || hitFace >= count / 3) throw new Error('Brush hit is not a valid face.');
  const position = geometry.getAttribute('position');
  const index = geometry.index;
  const result: number[] = [];
  const center = new THREE.Vector3(), a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  mesh.updateWorldMatrix(true, false);
  const radiusSquared = radius * radius;
  for (let offset = 0; offset < count; offset += 3) {
    const ia = index ? index.getX(offset) : offset, ib = index ? index.getX(offset + 1) : offset + 1, ic = index ? index.getX(offset + 2) : offset + 2;
    a.fromBufferAttribute(position, ia); b.fromBufferAttribute(position, ib); c.fromBufferAttribute(position, ic);
    center.copy(a).add(b).add(c).multiplyScalar(1 / 3).applyMatrix4(mesh.matrixWorld);
    if (center.distanceToSquared(point) <= radiusSquared || offset / 3 === hitFace) result.push(offset / 3);
  }
  if (!connected) return result;
  if (result.length > 50_000) throw new Error('Connected brush is limited to 50,000 candidate faces. Use a smaller radius.');
  // Union triangles sharing an indexed edge. A topological seam deliberately remains a boundary.
  const parents = new Uint32Array(result.length), edges = new Map<string, number>();
  for (let i = 0; i < parents.length; i++) parents[i] = i;
  const root = (value: number): number => { while (parents[value] !== value) { parents[value] = parents[parents[value]]; value = parents[value]; } return value; };
  let hitIndex = -1;
  for (let i = 0; i < result.length; i++) {
    const face = result[i], offset = face * 3;
    if (face === hitFace) hitIndex = i;
    const vertices = [0, 1, 2].map(corner => index ? index.getX(offset + corner) : offset + corner);
    for (const vertex of vertices) if (!Number.isInteger(vertex) || vertex < 0 || vertex >= position.count) throw new Error('Mesh contains an invalid index.');
    for (let corner = 0; corner < 3; corner++) {
      const a = vertices[corner], b = vertices[(corner + 1) % 3];
      if (a === b) continue;
      const key = a < b ? `${a}:${b}` : `${b}:${a}`, other = edges.get(key);
      if (other === undefined) edges.set(key, i); else parents[root(i)] = root(other);
    }
  }
  const selectedRoot = root(hitIndex);
  return result.filter((_, i) => root(i) === selectedRoot);
}

/** Extract two independent meshes while retaining original face winding, material slots and all vertex attributes. */
export function splitSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>): [THREE.Mesh, THREE.Mesh] {
  const { geometry, count } = validateMesh(mesh);
  const faceCount = count / 3;
  const bytesPerVertex = Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.itemSize * (attribute.array.BYTES_PER_ELEMENT || 8), 0);
  if (count * (bytesPerVertex + 24) + geometry.getAttribute('position').count * 8 > 256 * 1024 * 1024) throw new Error('This split would use too much memory; use a smaller mesh.');
  if (!selected.size || selected.size >= faceCount) throw new Error('Select some, but not all, faces.');
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= faceCount) throw new Error('Selection contains an invalid face.');
  const index = geometry.index;
  const attributes = Object.entries(geometry.attributes) as [string, THREE.BufferAttribute][];
  const vertexCount = geometry.getAttribute('position').count;
  const outputs = [new THREE.BufferGeometry(), new THREE.BufferGeometry()] as const;
  for (let side = 0; side < 2; side++) {
    const oldToNew = new Int32Array(vertexCount); oldToNew.fill(-1);
    const oldVertices: number[] = [], indices: number[] = [];
    const ranges: { start: number; count: number; materialIndex: number }[] = [];
    for (let face = 0; face < faceCount; face++) {
      if (selected.has(face) !== (side === 0)) continue;
      const offset = face * 3;
      for (let corner = 0; corner < 3; corner++) {
        const vertex = index ? index.getX(offset + corner) : offset + corner;
        if (!Number.isInteger(vertex) || vertex < 0 || vertex >= vertexCount) throw new Error('Mesh contains an invalid index.');
        if (oldToNew[vertex] < 0) { oldToNew[vertex] = oldVertices.length; oldVertices.push(vertex); }
        indices.push(oldToNew[vertex]);
      }
      for (const group of geometry.groups) {
        if (offset < group.start || offset >= group.start + group.count) continue;
        const last = ranges.at(-1), start = indices.length - 3, materialIndex = group.materialIndex ?? 0;
        if (last && last.materialIndex === materialIndex && last.start + last.count === start) last.count += 3;
        else ranges.push({ start, count: 3, materialIndex });
      }
    }
    for (const [name, attribute] of attributes) {
      const ctor = attribute.array.constructor as { new(length: number): THREE.TypedArray };
      const data = new ctor(oldVertices.length * attribute.itemSize);
      oldVertices.forEach((old, next) => {
        for (let component = 0; component < attribute.itemSize; component++) data[next * attribute.itemSize + component] = attribute.array[old * attribute.itemSize + component];
      });
      const nextAttribute = new THREE.BufferAttribute(data, attribute.itemSize, attribute.normalized);
      nextAttribute.name = attribute.name; nextAttribute.setUsage(attribute.usage);
      outputs[side].setAttribute(name, nextAttribute);
    }
    outputs[side].setIndex(indices);
    for (const range of ranges) outputs[side].addGroup(range.start, range.count, range.materialIndex);
    outputs[side].computeBoundingBox(); outputs[side].computeBoundingSphere();
  }
  return outputs.map((geometry, index) => {
    const clone = mesh.clone(false); clone.geometry = geometry; clone.name = `${mesh.name || 'mesh'} ${index === 0 ? 'selected' : 'remainder'}`; return clone;
  }) as [THREE.Mesh, THREE.Mesh];
}

/** Move vertices touched by selected faces. Neighboring faces sharing those vertices also move. */
export function moveSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>, offset: THREE.Vector3): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh);
  if (!selected.size) throw new Error('Select faces first.');
  if (![offset.x, offset.y, offset.z].every(Number.isFinite) || offset.lengthSq() === 0) throw new Error('Enter a finite, nonzero movement.');
  if (geometry.getAttribute('tangent')) throw new Error('Moving tangent-bearing meshes is not supported yet.');
  const faceCount = count / 3;
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= faceCount) throw new Error('Selection contains an invalid face.');
  const source = geometry.getAttribute('position');
  if (!(source.array instanceof Float32Array) || source.normalized) throw new Error('Moving requires non-normalized float positions.');
  if (Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.array.byteLength, 0) > 128 * 1024 * 1024) throw new Error('This mesh is too large to edit safely.');
  const copy = geometry.clone();
  const positions = copy.getAttribute('position') as THREE.BufferAttribute;
  const vertices = new Set<number>();
  for (const face of selected) for (let corner = 0; corner < 3; corner++) vertices.add(copy.index ? copy.index.getX(face * 3 + corner) : face * 3 + corner);
  for (const vertex of vertices) positions.setXYZ(vertex, positions.getX(vertex) + offset.x, positions.getY(vertex) + offset.y, positions.getZ(vertex) + offset.z);
  positions.needsUpdate = true;
  copy.computeVertexNormals(); copy.computeBoundingBox(); copy.computeBoundingSphere();
  const result = mesh.clone(false); result.geometry = copy; return result;
}

/** A face grows across any shared vertex, matching Inca's face selection semantics. */
export function resizeFaceSelection(mesh: THREE.Mesh, selected: ReadonlySet<number>, shrink: boolean): Set<number> {
  const { geometry, count } = validateMesh(mesh);
  const vertices = geometry.getAttribute('position').count, faceCount = count / 3;
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= faceCount) throw new Error('Selection contains an invalid face.');
  const marked = new Uint8Array(vertices), index = geometry.index;
  for (let face = 0; face < faceCount; face++) {
    if (selected.has(face) === shrink) continue;
    for (let corner = 0; corner < 3; corner++) {
      const vertex = index ? index.getX(face * 3 + corner) : face * 3 + corner;
      if (!Number.isInteger(vertex) || vertex < 0 || vertex >= vertices) throw new Error('Mesh contains an invalid index.');
      marked[vertex] = 1;
    }
  }
  const result = new Set<number>();
  for (let face = 0; face < faceCount; face++) {
    if (shrink && !selected.has(face)) continue;
    let touching = false;
    for (let corner = 0; corner < 3; corner++) {
      const vertex = index ? index.getX(face * 3 + corner) : face * 3 + corner;
      if (!Number.isInteger(vertex) || vertex < 0 || vertex >= vertices) throw new Error('Mesh contains an invalid index.');
      if (marked[vertex]) touching = true;
    }
    if (shrink ? !touching : touching) result.add(face);
  }
  return result;
}

/** Smooth selected vertices using Humanoit's triangle-neighbor topology; seams remain separate. */
export function smoothSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>, strength: number): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh);
  const positions = geometry.getAttribute('position');
  if (!selected.size) throw new Error('Select faces first.');
  if (!Number.isFinite(strength) || strength <= 0 || strength > 1) throw new Error('Smoothing strength must be greater than 0 and at most 1.');
  if (geometry.getAttribute('tangent')) throw new Error('Smoothing tangent-bearing meshes is not supported yet.');
  if (!(positions.array instanceof Float32Array) || positions.normalized) throw new Error('Smoothing requires non-normalized float positions.');
  const estimate = Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.array.byteLength, 0) * 2 + count * 16 + positions.count * 16;
  if (estimate > 256 * 1024 * 1024) throw new Error('This mesh is too large to smooth safely.');
  const faces = count / 3, indices = new Uint32Array(count), selectedVertices = new Uint8Array(positions.count);
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= faces) throw new Error('Selection contains an invalid face.');
  for (let i = 0; i < count; i++) {
    const vertex = geometry.index ? geometry.index.getX(i) : i;
    if (!Number.isInteger(vertex) || vertex < 0 || vertex >= positions.count) throw new Error('Mesh contains an invalid index.');
    indices[i] = vertex;
    if (selected.has(Math.floor(i / 3))) selectedVertices[vertex] = 1;
  }
  const { offsets, neighbors } = topology(positions.count, indices);
  const copy = geometry.clone(), output = copy.getAttribute('position') as THREE.BufferAttribute;
  for (let vertex = 0; vertex < positions.count; vertex++) {
    if (!selectedVertices[vertex]) continue;
    const begin = offsets[vertex], end = offsets[vertex + 1];
    if (begin === end) continue;
    let x = 0, y = 0, z = 0;
    for (let j = begin; j < end; j++) { const neighbor = neighbors[j]; x += positions.getX(neighbor); y += positions.getY(neighbor); z += positions.getZ(neighbor); }
    const inverse = 1 / (end - begin);
    output.setXYZ(vertex, positions.getX(vertex) * (1 - strength) + x * inverse * strength, positions.getY(vertex) * (1 - strength) + y * inverse * strength, positions.getZ(vertex) * (1 - strength) + z * inverse * strength);
  }
  output.needsUpdate = true; copy.computeVertexNormals(); copy.computeBoundingBox(); copy.computeBoundingSphere();
  const result = mesh.clone(false); result.geometry = copy; return result;
}

/**
 * Port of Inca op_extrude_faces' keep-together, one-division, local-normal path.
 * The browser mesh uses triangles and per-vertex attributes rather than Inca polygons/per-corner UVs.
 */
export function extrudeSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>, distance: number): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh);
  const position = geometry.getAttribute('position'), vertexCount = position.count;
  if (!selected.size) throw new Error('Select faces first.');
  if (selected.size > 50_000) throw new Error('Extrusion is limited to 50,000 selected faces at once.');
  if (!Number.isFinite(distance) || distance === 0) throw new Error('Enter a finite, nonzero extrusion distance.');
  if (geometry.getAttribute('tangent')) throw new Error('Extruding tangent-bearing meshes is not supported yet.');
  if (!(position.array instanceof Float32Array) || position.normalized) throw new Error('Extrusion requires non-normalized float positions.');
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= count / 3) throw new Error('Selection contains an invalid face.');
  const sourceBytes = Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.array.byteLength, 0);
  const bytesPerVertex = Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.itemSize * attribute.array.BYTES_PER_ELEMENT, 0);
  if (sourceBytes * 2 + selected.size * (bytesPerVertex * 3 + 600) + count * 8 > 256 * 1024 * 1024) throw new Error('This extrusion would use too much memory.');
  const index = geometry.index;
  const getVertex = (offset: number) => {
    const vertex = index ? index.getX(offset) : offset;
    if (!Number.isInteger(vertex) || vertex < 0 || vertex >= vertexCount) throw new Error('Mesh contains an invalid index.');
    return vertex;
  };
  type Edge = { a: number; b: number; face: number; count: number };
  const edges = new Map<string, Edge>(), normalSums = new Map<number, THREE.Vector3>();
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3(), normal = new THREE.Vector3();
  for (const face of selected) {
    const vertices = [getVertex(face * 3), getVertex(face * 3 + 1), getVertex(face * 3 + 2)];
    if (new Set(vertices).size !== 3) throw new Error('Cannot extrude a degenerate selected triangle.');
    a.fromBufferAttribute(position, vertices[0]); b.fromBufferAttribute(position, vertices[1]); c.fromBufferAttribute(position, vertices[2]);
    normal.subVectors(b, a).cross(c.sub(a));
    if (!Number.isFinite(normal.lengthSq()) || normal.lengthSq() < 1e-30) throw new Error('Cannot extrude a degenerate selected triangle.');
    normal.normalize();
    for (let i = 0; i < 3; i++) {
      const v = vertices[i], next = vertices[(i + 1) % 3];
      const sum = normalSums.get(v) ?? new THREE.Vector3(); sum.add(normal); normalSums.set(v, sum);
      const key = v < next ? `${v}:${next}` : `${next}:${v}`;
      const edge = edges.get(key);
      if (!edge) edges.set(key, {a: v, b: next, face, count: 1});
      else {
        if (edge.count !== 1 || edge.a !== next || edge.b !== v) throw new Error('Selected faces have non-manifold or inconsistent edges.');
        edge.count++;
      }
    }
  }
  for (const sum of normalSums.values()) if (sum.lengthSq() < 1e-24) throw new Error('Selected vertex normals cancel; cannot extrude safely.');
  const boundary = Array.from(edges.values()).filter(edge => edge.count === 1);
  if (count / 3 + boundary.length * 2 > MAX_FACES) throw new Error('Extrusion would exceed the face limit.');
  const duplicates = new Map<number, number>(), vertices = Array.from(normalSums.keys()).sort((x, y) => x - y);
  vertices.forEach((vertex, i) => duplicates.set(vertex, vertexCount + i));
  const output = new THREE.BufferGeometry();
  for (const [name, attribute] of Object.entries(geometry.attributes) as [string, THREE.BufferAttribute][]) {
    const ctor = attribute.array.constructor as { new(length: number): THREE.TypedArray };
    const data = new ctor((vertexCount + vertices.length) * attribute.itemSize);
    data.set(attribute.array);
    vertices.forEach((vertex, i) => {
      for (let component = 0; component < attribute.itemSize; component++) data[(vertexCount + i) * attribute.itemSize + component] = attribute.array[vertex * attribute.itemSize + component];
    });
    const next = new THREE.BufferAttribute(data, attribute.itemSize, attribute.normalized); next.name = attribute.name; next.setUsage(attribute.usage); output.setAttribute(name, next);
  }
  const outputPositions = output.getAttribute('position') as THREE.BufferAttribute;
  for (const vertex of vertices) {
    const displacement = normalSums.get(vertex)!.clone().normalize().multiplyScalar(distance), duplicate = duplicates.get(vertex)!;
    const x = position.getX(vertex) + displacement.x, y = position.getY(vertex) + displacement.y, z = position.getZ(vertex) + displacement.z;
    if (![x, y, z].every(value => Number.isFinite(value) && Math.abs(value) <= 3.402823466e38)) { output.dispose(); throw new Error('Extrusion would produce invalid positions.'); }
    outputPositions.setXYZ(duplicate, x, y, z);
  }
  const outIndices = new Uint32Array(count + boundary.length * 6);
  for (let offset = 0; offset < count; offset++) {
    const vertex = getVertex(offset); outIndices[offset] = selected.has(Math.floor(offset / 3)) ? duplicates.get(vertex)! : vertex;
  }
  // Material indices for the original triangles; side walls inherit their selected face material.
  const faceMaterials = new Int32Array(count / 3);
  for (const group of geometry.groups) faceMaterials.fill(group.materialIndex ?? 0, group.start / 3, (group.start + group.count) / 3);
  for (const group of geometry.groups) output.addGroup(group.start, group.count, group.materialIndex);
  let offset = count;
  for (const edge of boundary) {
    const da = duplicates.get(edge.a)!, db = duplicates.get(edge.b)!;
    outIndices.set([edge.a, edge.b, db, edge.a, db, da], offset);
    if (geometry.groups.length) {
      const material = faceMaterials[edge.face], previous = output.groups.at(-1);
      if (previous && previous.materialIndex === material && previous.start + previous.count === offset) previous.count += 6;
      else output.addGroup(offset, 6, material);
    }
    offset += 6;
  }
  if (output.groups.length > 1024) { output.dispose(); throw new Error('Extrusion would create too many material groups.'); }
  output.setIndex(new THREE.BufferAttribute(outIndices, 1));
  output.computeVertexNormals(); output.computeBoundingBox(); output.computeBoundingSphere();
  const result = mesh.clone(false); result.geometry = output; return result;
}

/** Port of Inca's one-level subdivide_once for triangle meshes; each resulting quad is triangulated. */
export function subdivideMesh(mesh: THREE.Mesh, smooth: boolean): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh);
  const positions = geometry.getAttribute('position') as THREE.BufferAttribute, vertexCount = positions.count, faceCount = count / 3;
  if (!faceCount) throw new Error('Cannot subdivide an empty mesh.');
  if (faceCount * 6 > MAX_FACES || vertexCount > 3_000_000) throw new Error('Subdivision would exceed the mesh size limit.');
  if (geometry.getAttribute('tangent')) throw new Error('Subdivision of tangent-bearing meshes is not supported yet.');
  const attrs = Object.entries(geometry.attributes) as [string, THREE.BufferAttribute][];
  const supported = new Set(['position', 'normal', 'uv', 'uv1', 'uv2', 'uv3', 'color']);
  if (attrs.some(([name, attr]) => !supported.has(name) || !(attr.array instanceof Float32Array) || attr.normalized || attr.itemSize > 4)) throw new Error('Subdivision requires standard, non-normalized float vertex attributes.');
  // The map can contain three edges per triangle. Account for JS map/edge overhead as well as output buffers.
  const bytesPerVertex = attrs.reduce((sum, [, attr]) => sum + attr.itemSize * 4, 0);
  const estimated = faceCount * 900 + vertexCount * (bytesPerVertex * 2 + 100) + count * 24;
  if (estimated > 256 * 1024 * 1024) throw new Error('This mesh is too large to subdivide safely.');
  for (let v = 0; v < vertexCount; v++) if (![positions.getX(v), positions.getY(v), positions.getZ(v)].every(Number.isFinite)) throw new Error('Mesh has invalid positions.');
  type Edge = { a: number; b: number; first: number; second: number; count: number };
  const edges: Edge[] = [], edgeMap = new Map<number, number>(), faceEdges = new Uint32Array(count), faceVertices = new Uint32Array(count);
  const index = geometry.index;
  for (let face = 0; face < faceCount; face++) {
    const offset = face * 3;
    for (let i = 0; i < 3; i++) {
      const v = index ? index.getX(offset + i) : offset + i;
      if (!Number.isInteger(v) || v < 0 || v >= vertexCount) throw new Error('Mesh contains an invalid index.');
      faceVertices[offset + i] = v;
    }
    if (faceVertices[offset] === faceVertices[offset + 1] || faceVertices[offset + 1] === faceVertices[offset + 2] || faceVertices[offset + 2] === faceVertices[offset]) throw new Error('Cannot subdivide a degenerate triangle.');
    for (let i = 0; i < 3; i++) {
      const a = faceVertices[offset + i], b = faceVertices[offset + (i + 1) % 3];
      const low = Math.min(a, b), high = Math.max(a, b), key = low * vertexCount + high;
      let edgeIndex = edgeMap.get(key);
      if (edgeIndex === undefined) { edgeIndex = edges.length; edgeMap.set(key, edgeIndex); edges.push({ a: low, b: high, first: face, second: -1, count: 1 }); }
      else { const edge = edges[edgeIndex]; if (edge.count === 1) edge.second = face; edge.count++; }
      faceEdges[offset + i] = edgeIndex;
    }
  }
  const nextVertexCount = vertexCount + edges.length + faceCount, faceBase = vertexCount + edges.length;
  const output = new THREE.BufferGeometry();
  for (const [name, attribute] of attrs) {
    if (name === 'normal') continue;
    const size = attribute.itemSize, data = new Float32Array(nextVertexCount * size), source = attribute.array as Float32Array;
    data.set(source);
    for (let i = 0; i < edges.length; i++) {
      const edge = edges[i];
      for (let c = 0; c < size; c++) data[(vertexCount + i) * size + c] = (source[edge.a * size + c] + source[edge.b * size + c]) * .5;
    }
    for (let face = 0; face < faceCount; face++) for (let c = 0; c < size; c++) {
      const o = face * 3;
      data[(faceBase + face) * size + c] = (source[faceVertices[o] * size + c] + source[faceVertices[o + 1] * size + c] + source[faceVertices[o + 2] * size + c]) / 3;
    }
    const attr = new THREE.BufferAttribute(data, size); attr.name = attribute.name; attr.setUsage(attribute.usage); output.setAttribute(name, attr);
  }
  if (smooth) {
    const out = output.getAttribute('position') as THREE.BufferAttribute;
    const faceSums = new Float64Array(vertexCount * 3), edgeSums = new Float64Array(vertexCount * 3), boundarySums = new Float64Array(vertexCount * 3);
    const faceCounts = new Uint32Array(vertexCount), edgeCounts = new Uint32Array(vertexCount), boundaryCounts = new Uint32Array(vertexCount);
    for (let face = 0; face < faceCount; face++) for (let i = 0; i < 3; i++) {
      const vertex = faceVertices[face * 3 + i]; faceCounts[vertex]++;
      for (let c = 0; c < 3; c++) faceSums[vertex * 3 + c] += out.getComponent(faceBase + face, c);
    }
    for (let i = 0; i < edges.length; i++) {
      const edge = edges[i], isBoundary = edge.count !== 2;
      for (const [v, other] of [[edge.a, edge.b], [edge.b, edge.a]]) {
        edgeCounts[v]++;
        if (isBoundary) boundaryCounts[v]++;
        for (let c = 0; c < 3; c++) {
          edgeSums[v * 3 + c] += (positions.getComponent(v, c) + positions.getComponent(other, c)) * .5;
          if (isBoundary) boundarySums[v * 3 + c] += positions.getComponent(other, c);
        }
      }
      if (!isBoundary) for (let c = 0; c < 3; c++) {
        out.setComponent(vertexCount + i, c, (positions.getComponent(edge.a, c) + positions.getComponent(edge.b, c) + out.getComponent(faceBase + edge.first, c) + out.getComponent(faceBase + edge.second, c)) * .25);
      }
    }
    for (let v = 0; v < vertexCount; v++) {
      const n = edgeCounts[v], boundary = boundaryCounts[v];
      if (!n || (boundary && boundary !== 2)) continue;
      for (let c = 0; c < 3; c++) {
        const p = positions.getComponent(v, c);
        const value = boundary ? p * .75 + boundarySums[v * 3 + c] * .125 : (faceSums[v * 3 + c] / faceCounts[v] + 2 * edgeSums[v * 3 + c] / n + p * (n - 3)) / n;
        out.setComponent(v, c, value);
      }
    }
  }
  const outIndex = new Uint32Array(faceCount * 18);
  for (let face = 0; face < faceCount; face++) for (let i = 0; i < 3; i++) {
    const base = face * 3, vertex = faceVertices[base + i], next = vertexCount + faceEdges[base + i], previous = vertexCount + faceEdges[base + (i + 2) % 3], center = faceBase + face;
    outIndex.set([vertex, next, center, vertex, center, previous], face * 18 + i * 6);
  }
  output.setIndex(new THREE.BufferAttribute(outIndex, 1));
  for (const group of geometry.groups) output.addGroup(group.start * 6, group.count * 6, group.materialIndex);
  output.computeVertexNormals(); output.computeBoundingBox(); output.computeBoundingSphere();
  const result = mesh.clone(false); result.geometry = output; return result;
}

/** Port of Inca's op_reverse for selected triangles. Attribute-to-vertex mapping remains intact. */
export function reverseSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh), vertexCount = geometry.getAttribute('position').count;
  if (!selected.size) throw new Error('Select faces first.');
  if (geometry.getAttribute('tangent')) throw new Error('Reversing tangent-bearing meshes is not supported yet.');
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= count / 3) throw new Error('Selection contains an invalid face.');
  const bytes = Object.values(geometry.attributes).reduce((sum, attribute) => sum + attribute.array.byteLength, 0);
  if (bytes * 2 + count * 8 > 256 * 1024 * 1024) throw new Error('This mesh is too large to reverse safely.');
  const indices = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    const vertex = geometry.index ? geometry.index.getX(i) : i;
    if (!Number.isInteger(vertex) || vertex < 0 || vertex >= vertexCount) throw new Error('Mesh contains an invalid index.');
    indices[i] = vertex;
  }
  for (const face of selected) { const i = face * 3, tmp = indices[i]; indices[i] = indices[i + 2]; indices[i + 2] = tmp; }
  const output = geometry.clone(); output.setIndex(new THREE.BufferAttribute(indices, 1)); output.computeVertexNormals();
  const result = mesh.clone(false); result.geometry = output; return result;
}

/** Port of Inca op_poke: replace each selected triangle with three triangles around its centroid. */
export function pokeSelectedFaces(mesh: THREE.Mesh, selected: ReadonlySet<number>): THREE.Mesh {
  const { geometry, count } = validateMesh(mesh), faceCount = count / 3, vertexCount = geometry.getAttribute('position').count;
  if (!selected.size) throw new Error('Select faces first.');
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= faceCount) throw new Error('Selection contains an invalid face.');
  if (faceCount + selected.size * 2 > MAX_FACES) throw new Error('Poking would exceed the face limit.');
  if (geometry.getAttribute('tangent')) throw new Error('Poking tangent-bearing meshes is not supported yet.');
  const attrs = Object.entries(geometry.attributes) as [string, THREE.BufferAttribute][];
  const supported = new Set(['position', 'normal', 'uv', 'uv1', 'uv2', 'uv3', 'color']);
  if (attrs.some(([name, attr]) => !supported.has(name) || !(attr.array instanceof Float32Array) || attr.normalized || attr.itemSize > 4)) throw new Error('Poking requires standard, non-normalized float vertex attributes.');
  const bytes = attrs.reduce((sum, [, attr]) => sum + attr.array.byteLength, 0), bytesPerVertex = attrs.reduce((sum, [, attr]) => sum + attr.itemSize * 4, 0);
  if (bytes * 2 + selected.size * (bytesPerVertex + 64) + count * 16 > 256 * 1024 * 1024) throw new Error('This mesh is too large to poke safely.');
  const indices = new Uint32Array(count), index = geometry.index;
  for (let i = 0; i < count; i++) {
    const v = index ? index.getX(i) : i;
    if (!Number.isInteger(v) || v < 0 || v >= vertexCount) throw new Error('Mesh contains an invalid index.');
    indices[i] = v;
  }
  const ordered = [...selected].sort((a, b) => a - b), centers = new Map<number, number>();
  ordered.forEach((face, i) => centers.set(face, vertexCount + i));
  const output = new THREE.BufferGeometry();
  for (const [name, attr] of attrs) {
    if (name === 'normal') continue;
    const size = attr.itemSize, source = attr.array as Float32Array, data = new Float32Array((vertexCount + selected.size) * size);
    data.set(source);
    ordered.forEach((face, i) => {
      for (let c = 0; c < size; c++) data[(vertexCount + i) * size + c] = (source[indices[face * 3] * size + c] + source[indices[face * 3 + 1] * size + c] + source[indices[face * 3 + 2] * size + c]) / 3;
    });
    const next = new THREE.BufferAttribute(data, size); next.name = attr.name; next.setUsage(attr.usage); output.setAttribute(name, next);
  }
  const outIndex = new Uint32Array(count + selected.size * 6), faceOffsets = new Uint32Array(faceCount + 1);
  let offset = 0;
  for (let face = 0; face < faceCount; face++) {
    faceOffsets[face] = offset;
    const a = indices[face * 3], b = indices[face * 3 + 1], c = indices[face * 3 + 2], center = centers.get(face);
    if (center === undefined) { outIndex.set([a, b, c], offset); offset += 3; }
    else { outIndex.set([a, b, center, b, c, center, c, a, center], offset); offset += 9; }
  }
  faceOffsets[faceCount] = offset;
  for (const group of geometry.groups) {
    const start = faceOffsets[group.start / 3], end = faceOffsets[(group.start + group.count) / 3];
    output.addGroup(start, end - start, group.materialIndex);
  }
  output.setIndex(new THREE.BufferAttribute(outIndex, 1)); output.computeVertexNormals(); output.computeBoundingBox(); output.computeBoundingSphere();
  const result = mesh.clone(false); result.geometry = output; return result;
}
