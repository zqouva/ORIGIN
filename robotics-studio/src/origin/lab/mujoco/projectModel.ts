import type {RobotData} from '@/types';
import {generateMujocoXML} from '@/core/parsers';
import type {MujocoAsset} from './physics';

/** Build an explicit MJCF snapshot and load its required local assets. No remote
 * fetches or silent filename substitutions: ambiguous meshes are rejected. */
export async function buildMujocoProject(robot:RobotData, assets:Record<string,string>):Promise<{xml:string;assets:MujocoAsset[];warnings:string[]}> {
  const warnings:string[]=[];
  const xml=generateMujocoXML({...robot,selection:{type:null,id:null}}, {addFloatBase:true,includeSceneHelpers:true,includeActuators:false,meshdir:'meshes/',preserveNumericPrecision:true,onWarning:message=>warnings.push(message)});
  const doc=new DOMParser().parseFromString(xml,'application/xml');
  if(doc.querySelector('parsererror')) throw new Error('Could not generate a valid MuJoCo document.');
  const files=[...doc.querySelectorAll('mesh[file]')].map(e=>e.getAttribute('file')!);
  const packed:MujocoAsset[]=[];
  for(const file of new Set(files)) {
    if(file.startsWith('/') || file.includes('..') || file.includes('\\') || /^[a-z][a-z0-9+.-]*:/i.test(file)) throw new Error(`Unsupported mesh path: ${file}`);
    const name=file.split('/').pop()!.toLowerCase();
    const matches=[...new Set(Object.entries(assets).filter(([key])=>key.split('/').pop()?.toLowerCase()===name).map(([,url])=>url))];
    if(matches.length!==1) throw new Error(matches.length?`Ambiguous mesh asset: ${file}`:`Missing mesh asset: ${file}`);
    if(!matches[0].startsWith('blob:')&&!matches[0].startsWith('data:')) throw new Error(`Mesh must be a local workspace asset: ${file}`);
    const response=await fetch(matches[0]); if(!response.ok) throw new Error(`Could not read mesh: ${file}`);
    packed.push({path:`meshes/${file}`,bytes:new Uint8Array(await response.arrayBuffer())});
  }
  // Textures and non-mesh external assets need their own validated mappings.
  if(doc.querySelector('texture[file], hfield[file]')) throw new Error('External textures or height fields are not supported by this MuJoCo preview.');
  return {xml,assets:packed,warnings};
}
