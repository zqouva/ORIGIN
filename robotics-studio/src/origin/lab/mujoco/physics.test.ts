import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import loadMujoco from '@mujoco/mujoco';
import {MujocoPhysics} from './physics';
const mj=await loadMujoco({wasmBinary:await readFile('node_modules/@mujoco/mujoco/mujoco.wasm')});
const xml=`<mujoco><option timestep="0.002"/><worldbody><geom type="plane" size="2 2 .1"/><body pos="0 0 1"><freejoint/><geom type="sphere" size=".1" mass="1"/><site name="tip" pos="0 0 -.1"/></body></worldbody></mujoco>`;
test('MuJoCo WASM exposes physical mass, gravity bias, point Jacobian and restores full integration state',()=>{
 const sim=MujocoPhysics.create(mj,xml);
 try {
  const d=sim.dynamics(['tip']);assert.equal(d.mass.length,6);assert.ok(Math.abs(d.mass[0][0]-1)<1e-12);assert.ok(Math.abs(d.mass[3][3]-.004)<1e-12);assert.ok(Math.abs(d.bias[2]-9.81)<1e-12);
  assert.equal(d.jacobian.length,3);assert.ok(Math.abs(d.jacobian[0][4]+.1)<1e-12);assert.ok(Math.abs(d.jacobian[1][3]-.1)<1e-12);
  assert.ok(d.jacobianDot.flat().every(x=>Math.abs(x)<1e-12));assert.throws(()=>sim.dynamics(['missing']),/site not found/);
  const before=sim.snapshot();sim.step(undefined,100); const first=sim.snapshot();assert.ok(sim.data.qpos[2]<.82);
  sim.restore(before);sim.step(undefined,100);assert.deepEqual(sim.snapshot(),first);
  assert.throws(()=>sim.restore([1]),/snapshot/);
 }finally{sim.close();}
 assert.throws(()=>sim.step(),/closed/);
});
test('MuJoCo virtual filesystem loads includes and rejects path traversal',()=>{
 const include=new TextEncoder().encode('<mujocoinclude><worldbody><body><freejoint/><geom size=".2" mass="1"/></body></worldbody></mujocoinclude>');
 const sim=MujocoPhysics.create(mj,'<mujoco><include file="part.xml"/></mujoco>',[{path:'part.xml',bytes:include}]);
 try {assert.equal(sim.model.nq,7);}finally{sim.close();}
 assert.throws(()=>MujocoPhysics.create(mj,xml,[{path:'../part.xml',bytes:include}]),/asset path/);
});

test('MuJoCo analytical Jacobian time derivative matches a finite difference',()=>{
 const sim=MujocoPhysics.create(mj,xml);
 try {
  sim.data.qvel.set([.1,.2,-.1,.4,.7,-.2]);sim.mj.mj_forward(sim.model,sim.data);
  const before=sim.dynamics(['tip']),pos=Array.from(sim.data.qpos as Float64Array),vel=Array.from(sim.data.qvel as Float64Array),dt=1e-6;
  const buffer=new mj.DoubleBuffer(pos.length);
  try {buffer.GetView().set(pos);mj.mj_integratePos(sim.model,buffer,vel,dt);sim.data.qpos.set(buffer.GetView());}finally{buffer.delete();}
  const after=sim.dynamics(['tip']);
  for(let i=0;i<3;i++)for(let j=0;j<sim.model.nv;j++)assert.ok(Math.abs((after.jacobian[i][j]-before.jacobian[i][j])/dt-before.jacobianDot[i][j])<1e-6,`${i},${j}`);
 }finally{sim.close();}
});

test('MuJoCo mass and Jacobians feed the weighted WBC in matching coordinates',async()=>{
 const {mujocoWbcModel}=await import('./wbcModel');
 const {solveWeightedWbc}=await import('../controllers/legged/weightedWbc');
 const model='<mujoco><worldbody><body pos="0 0 1"><freejoint/><geom type="box" size=".1 .1 .1" mass="1"/><body pos="0 0 -.1"><joint name="hip" type="hinge"/><geom type="capsule" fromto="0 0 0 0 0 -.2" size=".02" mass=".1"/><site name="foot" pos="0 0 -.2"/></body></body></worldbody></mujoco>';
 const sim=MujocoPhysics.create(mj,model);
 try {
  const wbc=mujocoWbcModel(sim,['foot'],[true],[3],.5);
  assert.equal(wbc.mass.length,7);assert.equal(wbc.jacobian.length,3);
  const sol=solveWeightedWbc(wbc,{baseAcceleration:Array(6).fill(0),contactForces:[0,0,10.791],swingPosition:[0,0,0],swingVelocity:[0,0,0],measuredPosition:[0,0,0],measuredVelocity:[0,0,0],swingKp:2,swingKd:3,weights:{base:1,swing:1,contactForce:1}});
  assert.ok(sol.maxViolation<1e-5);assert.ok(Math.abs(sol.forces[2]-10.791)<1e-4);assert.ok(Math.abs(sol.torques[0])<=3);
  assert.throws(()=>mujocoWbcModel(sim,['missing'],[true],[3],.5),/site not found/);
 }finally{sim.close();}
});

test('WASM dynamics and contact trajectory match native MuJoCo 4.2.0 reference',()=>{
 // Reference computed with Python mujoco 4.2.0 on the same XML and initial state.
 const model='<mujoco><option timestep="0.002"/><worldbody><geom type="plane" size="2 2 .1"/><body pos="0 0 1"><freejoint/><geom type="box" size=".1 .1 .1" mass="1"/><body pos="0 0 -.1"><joint name="hip" type="hinge" damping=".1"/><geom type="capsule" fromto="0 0 0 0 0 -.2" size=".02" mass=".1"/><site name="foot" pos="0 0 -.2"/></body></body></worldbody></mujoco>';
 const sim=MujocoPhysics.create(mj,model);
 const near=(actual:number[],expected:number[],tol=1e-10)=>{assert.equal(actual.length,expected.length);actual.forEach((x,i)=>assert.ok(Math.abs(x-expected[i])<tol,`${i}: ${x} vs ${expected[i]}`));};
 try{
  sim.data.qvel.set([.1,.2,-.1,.4,.7,-.2,.3]);const d=sim.dynamics(['foot']);
  near(d.mass.flat(),[1.1,0,0,0,-.02,0,0,0,1.1,0,.02,0,0,0,0,0,1.1,0,0,0,0,0,.02,0,.011106784313725492,0,0,0,-.02,0,0,0,.011106784313725492,0,0,0,0,0,0,0,.0066861960784313735,.000019529411764705885,0,0,0,0,0,.000019529411764705885,.000019529411764705885]);
  near(d.bias,[.0016,.0028,10.804,.0006229835294117666,-.00035599058823529515,0,0]);near(d.passive,[0,0,0,0,0,0,-.03]);
  near(d.jacobian.flat(),[1,0,0,0,-.3,0,0,0,1,0,.3,0,0,0,0,0,1,0,0,0,0]);
  near(d.jacobianDot.flat(),[0,0,0,.06,0,0,0,0,0,0,0,.06,0,0,0,0,0,.12,.21,0,0]);
  sim.data.qfrc_applied[6]=.4;sim.step(undefined,350);
  near(Array.from(sim.data.qpos as Float64Array),[.35309419973661815,-.006846143509393942,.11404599835023857,.6290196019931805,.16892247492030912,.7442888867564679,-.14776193970693294,2.798209595869541],1e-7);
  near(Array.from(sim.data.qvel as Float64Array),[.05642862430418698,-.05025727524332382,.10001680513716127,-.031517035566619604,.6045792773640536,.2573010928881264,4.0013999391654576],1e-7);
  assert.equal(sim.data.ncon,2);
 }finally{sim.close();}
});

test('free-base spawn grounds collision shapes without altering joint coordinates', async () => {
 const {groundFreeBase}=await import('./groundSpawn');
 const xml='<mujoco><worldbody><body pos="0 0 0"><freejoint/><geom type="box" pos="0 0 -0.3" size="0.1 0.1 0.2" mass="1" group="3"/></body></worldbody></mujoco>';
 const sim=MujocoPhysics.create(mj,xml);
 try { assert.equal(groundFreeBase(sim),true); assert.ok(Math.abs(sim.data.qpos[2]-.502)<1e-9); assert.ok(Math.abs(sim.data.geom_xpos[2]-.202)<1e-9); }
 finally { sim.close(); }
});
