import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formulateWeightedTasks, solveWeightedWbc, type WbcTargets } from './weightedWbc';
import type { WbcModel } from './wbcTasks';

const model = (): WbcModel => {
  const n=7;
  const mass=Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>Number(i===j)));
  const jacobian=Array.from({length:3},(_,i)=>Array.from({length:n},(_,j)=>Number(i===j)));
  return {mass,nonlinear:[0,0,9,0,0,0,2],jacobian,jacobianDot:jacobian.map(row=>row.map(()=>0)),velocity:Array(n).fill(0),contacts:[true],torqueLimits:[10],friction:.5};
};
const targets = (): WbcTargets => ({ baseAcceleration:Array(6).fill(0), contactForces:[0,0,9], swingPosition:[0,0,0], swingVelocity:[0,0,0], measuredPosition:[0,0,0], measuredVelocity:[0,0,0], swingKp:2,swingKd:3,weights:{base:1,swing:1,contactForce:1} });

test('weighted WBC solves floating-base balance with contact and torque constraints', () => {
 const result=solveWeightedWbc(model(),targets());
 assert.ok(result.maxViolation < 1e-6);
 assert.ok(Math.abs(result.forces[2]-9)<1e-5);
 assert.ok(Math.abs(result.acceleration[2])<1e-6);
 assert.ok(Math.abs(result.acceleration[6]-result.torques[0]+2)<1e-6);
});

test('swing task uses Cartesian PD minus Jdot v and excludes stance feet', () => {
 const m=model(); m.contacts=[false]; m.velocity[0]=2; m.jacobianDot[0][0]=.5;
 const t=targets(); t.swingPosition=[2,0,0]; t.measuredPosition=[1,0,0]; t.swingVelocity=[1,0,0];
 const [swing]=formulateWeightedTasks(m,t);
 assert.equal(swing.a.length,3); assert.equal(swing.b[0],4); assert.equal(swing.a[0][0],1);
});

test('weighted WBC reports infeasible models instead of sending invalid commands', () => {
 const m=model(); m.friction=0; m.nonlinear[0]=3;
 assert.throws(()=>solveWeightedWbc(m,targets()), /WBC QP failed/);
 assert.throws(()=>solveWeightedWbc(model(),targets(),0), /regularization/);
});

test('centroidal target includes momentum derivative and desired joint acceleration', async () => {
 const {centroidalBaseAcceleration}=await import('./weightedWbc');
 const a=Array.from({length:6},(_,i)=>Array.from({length:7},(_,j)=>j===i?2:j===6?1:0));
 const adot=Array.from({length:6},()=>[0,0,0,0,0,0,.5]);
 const base=centroidalBaseAcceleration(a,adot,[0,0,0,0,0,0,2],Array(6).fill(10),[.5],[.1],.2);
 base.forEach(x=>assert.ok(Math.abs(x-3.5)<1e-12));
 assert.throws(()=>centroidalBaseAcceleration(a.map(row=>row.map(()=>0)),adot,[0,0,0,0,0,0,2],Array(6).fill(10),[.5],[.1],.2),/Singular/);
});
