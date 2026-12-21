import * as THREE from 'three';

/** Split a rigid triangle surface by a plane in scene coordinates. Interpolates
 * all vertex attributes, including UVs, at cut edges. Does not cap the cut. */
export function splitMeshByPlane(scene: THREE.Object3D, mesh: THREE.Mesh, axis: 'x'|'y'|'z', offset: number): [THREE.Mesh, THREE.Mesh] {
  if (!Number.isFinite(offset)) throw new Error('Enter a finite plane coordinate.');
  if (!mesh.parent) throw new Error('Mesh is not in the scene.');
  let parent: THREE.Object3D | null = mesh;
  while (parent && parent !== scene) parent = parent.parent;
  if (!parent) throw new Error('Mesh is not in the scene.');
  scene.updateWorldMatrix(true, true);
  if (Math.abs(scene.matrixWorld.determinant()) < 1e-12) throw new Error('The scene transform is singular.');
  const matrix = new THREE.Matrix4().copy(scene.matrixWorld).invert().multiply(mesh.matrixWorld);
  const geometry = mesh.geometry;
  if (Object.keys(geometry.morphAttributes).length || (mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh) throw new Error('Only rigid meshes can be split.');
  if (geometry.drawRange.start !== 0 || Number.isFinite(geometry.drawRange.count)) throw new Error('Meshes with restricted draw ranges are not supported.');
  const attrs = Object.entries(geometry.attributes);
  const position = geometry.getAttribute('position');
  if (!position || position.itemSize !== 3 || attrs.some(([,a])=>a.itemSize > 4)) throw new Error('Unsupported vertex attributes.');
  const index = geometry.index;
  const count = index ? index.count : position.count;
  if (count % 3) throw new Error('Mesh is not a triangle list.');
  // A cut can expand each input triangle into three; leave room for the JS arrays and output buffers.
  const estimatedBytes = count * attrs.reduce((sum, [, attr]) => sum + attr.itemSize, 0) * 3 * 8;
  if (estimatedBytes > 512 * 1024 * 1024) throw new Error('This mesh is too complex to split safely in the browser. Simplify it first.');
  const get = (a: THREE.BufferAttribute | THREE.InterleavedBufferAttribute, i: number, k: number) => [a.getX(i), a.getY(i), a.getZ(i), a.getW(i)][k];
  type Vertex = {values: number[][]; distance: number};
  const vertex = (i: number): Vertex => {
    const values = attrs.map(([,a]) => Array.from({length:a.itemSize}, (_,k) => get(a,i,k)));
    const p = new THREE.Vector3(position.getX(i),position.getY(i),position.getZ(i)).applyMatrix4(matrix);
    return {values, distance:p[axis]-offset};
  };
  const intersection = (a: Vertex,b: Vertex): Vertex => {
    const t=a.distance/(a.distance-b.distance);
    return {distance:0, values:a.values.map((v,i)=>v.map((x,k)=>x+(b.values[i][k]-x)*t))};
  };
  const result = [attrs.map(()=>[] as number[]),attrs.map(()=>[] as number[])];
  const groups: {start:number;count:number;materialIndex:number}[][] = [[],[]];
  let groupIndex=0;
  for (let n=0;n<count;n+=3) {
    const triangles=[vertex(index ? index.getX(n) : n),vertex(index ? index.getX(n+1) : n+1),vertex(index ? index.getX(n+2) : n+2)];
    while(groupIndex+1<geometry.groups.length && n>=geometry.groups[groupIndex].start+geometry.groups[groupIndex].count) groupIndex++;
    const material=geometry.groups[groupIndex]?.materialIndex ?? 0;
    for(let side=0;side<2;side++) {
      if (side===1 && triangles.every(v=>v.distance===0)) continue;
      const inside=(v:Vertex)=>side===0 ? v.distance<=0 : v.distance>=0;
      const polygon: Vertex[]=[];
      for(let j=0;j<3;j++) {
        const a=triangles[j], b=triangles[(j+1)%3], ai=inside(a),bi=inside(b);
        if(ai) polygon.push(a);
        if(ai!==bi && a.distance!==0 && b.distance!==0) polygon.push(intersection(a,b));
      }
      for(let j=1;j+1<polygon.length;j++) {
        const before=result[side][0].length/attrs[0][1].itemSize;
        for(const v of [polygon[0],polygon[j],polygon[j+1]]) v.values.forEach((values,i)=>result[side][i].push(...values));
        const gs=groups[side], last=gs[gs.length-1];
        if(last && last.materialIndex===material && last.start+last.count===before) last.count+=3;
        else gs.push({start:before,count:3,materialIndex:material});
      }
    }
  }
  if (!result[0][0].length || !result[1][0].length) throw new Error('Plane does not split this mesh into two nonempty pieces.');
  return result.map((values,side) => {
    const output = new THREE.BufferGeometry();
    attrs.forEach(([name,attr],i) => output.setAttribute(name,new THREE.Float32BufferAttribute(values[i],attr.itemSize)));
    if (geometry.groups.length) groups[side].forEach(g=>output.addGroup(g.start,g.count,g.materialIndex));
    output.computeBoundingBox(); output.computeBoundingSphere();
    const clone=mesh.clone(false); clone.geometry=output; clone.name=`${mesh.name || 'mesh'} ${side===0?'below':'above'} ${axis}=${offset}`;
    return clone;
  }) as [THREE.Mesh,THREE.Mesh];
}
