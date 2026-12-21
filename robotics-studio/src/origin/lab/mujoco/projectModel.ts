import * as THREE from 'three';
import {disposeObject3D} from '@/shared/utils/three/dispose';
import type {RobotData} from '@/types';
import {generateMujocoXML} from '@/core/parsers';
import type {MujocoAsset} from './physics';

export type MujocoGlbVisual = { body:string; mesh:string; url:string; pos:number[]; quat:number[]; scale:number[] };

/** Build an explicit MJCF snapshot and load its required local assets. No remote
 * fetches or silent filename substitutions: ambiguous meshes are rejected. */
export async function buildMujocoProject(robot:RobotData, assets:Record<string,string>):Promise<{xml:string;assets:MujocoAsset[];warnings:string[];visuals:MujocoGlbVisual[]}> {
  const warnings:string[]=[];
  let xml=generateMujocoXML({...robot,selection:{type:null,id:null}}, {addFloatBase:true,includeSceneHelpers:true,includeActuators:false,meshdir:'meshes/',preserveNumericPrecision:true,onWarning:message=>warnings.push(message)});
  const doc=new DOMParser().parseFromString(xml,'application/xml');
  if(doc.querySelector('parsererror')) throw new Error('Could not generate a valid MuJoCo document.');
  const files=[...doc.querySelectorAll('mesh[file]')].map(e=>e.getAttribute('file')!);
  const packed:MujocoAsset[]=[];
  const visuals:MujocoGlbVisual[]=[];
  const numbers=(value:string|null, fallback:number[], count:number):number[] => {
    if (!value) return fallback;
    const result=value.trim().split(/\s+/).map(Number);
    if(result.length!==count || !result.every(Number.isFinite)) throw new Error('Invalid GLB visual transform in generated MJCF.');
    return result;
  };
  for(const file of new Set(files)) {
    if(file.startsWith('/') || file.includes('..') || file.includes('\\') || /^[a-z][a-z0-9+.-]*:/i.test(file)) throw new Error(`Unsupported mesh path: ${file}`);
    const name=file.split('/').pop()!.toLowerCase();
    const matches=[...new Set(Object.entries(assets).filter(([key])=>key.split('/').pop()?.toLowerCase()===name).map(([,url])=>url))];
    if(matches.length!==1) throw new Error(matches.length?`Ambiguous mesh asset: ${file}`:`Missing mesh asset: ${file}`);
    if(!matches[0].startsWith('blob:')&&!matches[0].startsWith('data:')) throw new Error(`Mesh must be a local workspace asset: ${file}`);
    const response=await fetch(matches[0]); if(!response.ok) throw new Error(`Could not read mesh: ${file}`);
    const bytes=await response.arrayBuffer();
    if (/\.glb$/i.test(file)) {
      // MuJoCo cannot load GLB. Bake its scene transforms to STL locally; MuJoCo
      // uses a convex hull for mesh geoms, so textures and concavity are lost.
      const manager=new THREE.LoadingManager();
      manager.setURLModifier(value=>{
        if(value.startsWith('blob:') || value.startsWith('data:')) return value;
        throw new Error('GLB must be self-contained; external resources are not supported.');
      });
      const [{GLTFLoader},{STLExporter},{createMeshHull}]=await Promise.all([
        import('three/examples/jsm/loaders/GLTFLoader.js'),
        import('three/examples/jsm/exporters/STLExporter.js'),
        import('../meshHull'),
      ]);
      // Remember authored body-relative visual transforms before MuJoCo recenters
      // its compiled mesh. Physics receives a hull; the viewer can draw the GLB.
      for (const asset of doc.querySelectorAll('asset > mesh[file]')) {
        if (asset.getAttribute('file')!==file) continue;
        const mesh=asset.getAttribute('name'); if (!mesh) continue;
        const scale=numbers(asset.getAttribute('scale'),[1,1,1],3);
        for (const geom of doc.querySelectorAll('worldbody body > geom[mesh][group="1"]')) {
          if (geom.getAttribute('mesh')!==mesh) continue;
          const body=geom.parentElement?.getAttribute('name'); if (!body) continue;
          visuals.push({body,mesh,url:matches[0],pos:numbers(geom.getAttribute('pos'),[0,0,0],3),quat:numbers(geom.getAttribute('quat'),[1,0,0,0],4),scale});
        }
      }
      const gltf=await new GLTFLoader(manager).parseAsync(bytes,'');
      try {
        let triangles=0;
        gltf.scene.traverse(object=>{
          const mesh=object as THREE.Mesh;
          if(!mesh.isMesh) return;
          if((mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh || Object.keys(mesh.geometry.morphAttributes).length) throw new Error(`Unsupported deformable GLB mesh: ${file}`);
          const position=mesh.geometry.getAttribute('position');
          if(!position) throw new Error(`GLB mesh has no positions: ${file}`);
          triangles+=(mesh.geometry.index?.count ?? position.count)/3;
        });
        if (!triangles || triangles > 1_000_000) throw new Error(`GLB must contain at most one million triangles: ${file}`);
        const hull=createMeshHull(gltf.scene,new THREE.Vector3(1,1,1),2_000_000);
        const hullGeometry=new THREE.BufferGeometry();
        const vertices=hull.vertices.map((value,i)=>value+hull.center.getComponent(i%3));
        hullGeometry.setAttribute('position',new THREE.Float32BufferAttribute(vertices,3));
        hullGeometry.setIndex(hull.indices);
        const hullMesh=new THREE.Mesh(hullGeometry);
        const stl=new STLExporter().parse(hullMesh,{binary:true}) as DataView;
        hullGeometry.dispose();
        (hullMesh.material as THREE.Material).dispose();
        const newFile=`${file}.stl`;
        for(const element of doc.querySelectorAll('mesh[file]')) if(element.getAttribute('file')===file) element.setAttribute('file',newFile);
        packed.push({path:`meshes/${newFile}`,bytes:new Uint8Array(stl.buffer,stl.byteOffset,stl.byteLength)});
        warnings.push(`Converted ${file} to a sampled convex STL hull for MuJoCo physics; the viewer attempts to draw the original GLB. This approximation is not a validated collision shape.`);
      } finally { disposeObject3D(gltf.scene,true); }
    } else packed.push({path:`meshes/${file}`,bytes:new Uint8Array(bytes)});
  }
  // Textures and non-mesh external assets need their own validated mappings.
  if(doc.querySelector('texture[file], hfield[file]')) throw new Error('External textures or height fields are not supported by this MuJoCo preview.');
  xml=new XMLSerializer().serializeToString(doc);
  return {xml,assets:packed,warnings,visuals};
}
