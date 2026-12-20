/** Compare real upstream Go2 model to native_reference.py; external assets are not bundled.
 * npx tsx scripts/test/mujoco/compare_go2.ts /path/to/unitree_go2 /tmp/go2.json */
import {readFile, readdir} from 'node:fs/promises';
import {join} from 'node:path';
import assert from 'node:assert/strict';
import loadMujoco from '@mujoco/mujoco';
import {MujocoPhysics, type MujocoAsset} from '../../../src/origin/lab/mujoco/physics';
const [root,reference]=process.argv.slice(2);if(!root||!reference)throw Error('Expected model directory and reference JSON.');
const expected=JSON.parse(await readFile(reference,'utf8'));
const assets:MujocoAsset[]=[{path:'mjx_go2_force.xml',bytes:await readFile(join(root,'mjx_go2_force.xml'))}];
for(const file of await readdir(join(root,'assets')))if(file.endsWith('.obj'))assets.push({path:`assets/${file}`,bytes:await readFile(join(root,'assets',file))});
const mj=await loadMujoco({wasmBinary:await readFile('node_modules/@mujoco/mujoco/mujoco.wasm')});
const sim=MujocoPhysics.create(mj,await readFile(join(root,'mjx_scene_force.xml'),'utf8'),assets);
try {
 sim.data.qpos.set(expected.qpos);sim.data.qvel.set(expected.qvel);
 const d=sim.dynamics(['FR_foot','FL_foot','RR_foot','RL_foot']);
 const near=(name:string,actual:number[],tol=1e-9)=>{assert.equal(actual.length,expected[name].length);let max=0;actual.forEach((x,i)=>{max=Math.max(max,Math.abs(x-expected[name][i]));});console.log(name,'maximum error',max);assert.ok(max<tol,`${name}: ${max}`);};
 near('mass',d.mass.flat());near('bias',d.bias);near('passive',d.passive);near('jacobian',d.jacobian.flat());near('jacobianDot',d.jacobianDot.flat());
 sim.step(Array.from({length:sim.model.nu},(_,i)=>-2+4*i/(sim.model.nu-1)),100);
 near('finalQpos',Array.from(sim.data.qpos as Float64Array),1e-6);near('finalQvel',Array.from(sim.data.qvel as Float64Array),1e-6);assert.equal(sim.data.ncon,expected.contacts);
 console.log('Upstream Go2 native/WASM dynamics and trajectory match.');
}finally{sim.close();}
