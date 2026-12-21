import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {unzipSync} from 'fflate';
import {JSDOM} from 'jsdom';
import loadMujoco from '@mujoco/mujoco';
import {generateMujocoXML} from '@/core/parsers';
import {MujocoPhysics} from './physics';
import {groundFreeBase} from './groundSpawn';
import {createVesperStand,applyVesperStand,clearVesperStand} from './vesperStand';

test('Vesper free-base standing assist has a tested neutral case but is not robust', {timeout:120000}, async()=>{
 const archive=unzipSync(new Uint8Array(await readFile('../Vesper-GLB-Articulated.originproj')));
 const workspace=JSON.parse(new TextDecoder().decode(archive['workspace/state.json']));
 const robot=workspace.components.vesper.robot;
 const xml=generateMujocoXML({...robot,selection:{type:null,id:null}},{addFloatBase:true,includeSceneHelpers:true,includeActuators:false,meshdir:'meshes/',preserveNumericPrecision:true});
 const win=new JSDOM('').window,doc=new win.DOMParser().parseFromString(xml,'application/xml');
 doc.querySelectorAll('geom[group="1"], asset > mesh').forEach(node=>node.remove());
 const stripped=new win.XMLSerializer().serializeToString(doc);
 const mj=await loadMujoco({wasmBinary:await readFile('node_modules/@mujoco/mujoco/mujoco.wasm')});
 const run=(offset:number)=>{
  const sim=MujocoPhysics.create(mj,stripped);assert.equal(groundFreeBase(sim),true);
  const controller=createVesperStand(sim,robot);sim.data.qpos[0]+=offset;sim.mj.mj_forward(sim.model,sim.data);
  let fall:number|null=null;
  for(let i=0;i<15000;i++){
   applyVesperStand(sim,controller);sim.step();
   if(sim.data.qpos[2]<.35 || sim.data.xmat[controller.pelvis*9+8]<Math.SQRT1_2){fall=sim.data.time;break;}
  }
  const output={fall,z:sim.data.qpos[2],upright:sim.data.xmat[controller.pelvis*9+8],time:sim.data.time};
  clearVesperStand(sim,controller);for(const j of controller.joints)assert.equal(sim.data.qfrc_applied[j.dof],0);
  sim.close();return output;
 };
 const neutral=run(0);assert.equal(neutral.fall,null);assert.ok(neutral.time>=29.99&&neutral.upright>.95&&neutral.z>.55);
 const disturbed=run(-.01);assert.ok(disturbed.fall!==null&&disturbed.fall<30);
 console.log('standing experiment', {neutral,disturbed});
});
