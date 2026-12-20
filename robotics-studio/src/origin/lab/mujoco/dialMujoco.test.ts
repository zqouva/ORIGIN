import {test} from 'node:test';import assert from 'node:assert/strict';import {readFile} from 'node:fs/promises';import loadMujoco from '@mujoco/mujoco';import {MujocoPhysics} from './physics';import {planMujocoDial,applyMujocoTargets} from './dialMujoco';
const mj=await loadMujoco({wasmBinary:await readFile('node_modules/@mujoco/mujoco/mujoco.wasm')});
const xml='<mujoco><option timestep=".01"/><worldbody><geom type="plane" size="2 2 .1"/><body pos="0 0 1"><freejoint/><geom type="box" size=".1 .1 .1" mass="1"/><body pos="0 0 -.1"><joint name="hinge" type="hinge" range="-1 1"/><geom type="capsule" fromto="0 0 0 0 0 -.2" size=".02" mass=".1"/></body></body></worldbody></mujoco>';
test('DIAL evaluates MuJoCo torque rollouts from identical full snapshots',()=>{
 const sim=MujocoPhysics.create(mj,xml),joint={qpos:7,dof:6,lower:-1,upper:1,effort:3};
 try {const state=sim.snapshot(),one=planMujocoDial(sim,state,[joint],.2,4),two=planMujocoDial(sim,state,[joint],.2,4);
  assert.deepEqual(one,two);assert.deepEqual(sim.snapshot(),state);assert.ok(Number.isFinite(one.cost));assert.ok(Math.abs(one.targets[0])<=1);
  applyMujocoTargets(sim,[joint],[1]);assert.equal(sim.data.qfrc_applied[6],3);sim.step();assert.ok(Number.isFinite(sim.data.qpos[7]));
  assert.throws(()=>planMujocoDial(sim,state,[{...joint,effort:0}],0,4),/Invalid/);
 }finally{sim.close();}
});
