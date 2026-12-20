import { test } from 'node:test';
import assert from 'node:assert/strict';
import { optimizeDial, UPSTREAM_DIAL_DEFAULTS } from './optimizer';
import { interpolateNodes, shiftNodes } from './reverse';
import { dialJointTargets, dialTorques, footStepHeights } from './environmentMath';
const close=(a:number,b:number)=>assert.ok(Math.abs(a-b)<1e-8,`${a} != ${b}`);

test('diffusion scan invokes the configured initial and receding passes', () => {
 const config={...UPSTREAM_DIAL_DEFAULTS,samples:2,horizon:4,nodes:3,initialIterations:3,iterations:2};
 let calls=0; const evaluate=(a:number[][])=>{calls++; return -a.reduce((s,x)=>s+(x[0]-.3)**2,0)/a.length;};
 const initial=[[0],[0],[0]];
 const first=optimizeDial(initial,config,()=>.3,evaluate,true); assert.equal(first.passes,3); assert.equal(calls,9); assert.deepEqual(initial,[[0],[0],[0]]);
 const warm=optimizeDial(first.mean,config,()=>.3,evaluate,false,1); assert.equal(warm.passes,2); assert.equal(calls,15);
 assert.ok(warm.mean[0][0] > 0); assert.equal(warm.rewards.length,3);
});

test('shift from interpolated actions supports multiple executed controls', () => {
 const nodes=[[0],[.3],[.8]], actions=interpolateNodes(nodes,4), shifted=shiftNodes(nodes,4,2);
 close(shifted[0][0],actions[2][0]); close(shifted[2][0],0);
 assert.throws(()=>shiftNodes(nodes,4,0),/shift/);
});

test('BaseEnv action scaling and PD torques respect physical and actuator ranges', () => {
 const target=dialJointTargets([-1,0,1], [[-2,2],[-2,2],[-2,2]], [[-1,1],[-1,1],[-1,1]]);
 assert.deepEqual(target,[-1,0,1]);
 assert.deepEqual(dialTorques(target,[0,0,0],[0,.5,-1],[10,10,10],[1,1,1],[[-3,3],[-3,3],[-3,3]]),[-3,-.5,3]);
 assert.throws(()=>dialTorques([1],[],[],[],[],[]),/Invalid/);
});

test('upstream gait timing repeats and standing stays on the ground', () => {
 assert.deepEqual(footStepHeights(1,1,.1,[0,.5],0),[0,0]);
 const a=footStepHeights(.5,2,.08,[0,.5],0.125), b=footStepHeights(.5,2,.08,[0,.5],0.625);
 a.forEach((v,i)=>{close(v,b[i]); assert.ok(v>=0 && v<=.08);});
 assert.throws(()=>footStepHeights(1.1,1,.1,[0],0),/Invalid/);
});

test('Go2 foot-height targets match the pinned JAX function', () => {
 const fixtures: Array<[number, number[]]> = [
  [0,[0,.0799999982,.0799999982,0]],
  [.125,[.0113851605,.0113851987,.0113851987,.0113851605]],
  [.3,[.0673002824,0,0,.0673002824]],
  [-.1,[0,.0332332030,.0332332030,0]],
 ];
 for (const [t,expected] of fixtures) footStepHeights(.45,2,.08,[0,.5,.5,0],t).forEach((v,i)=>assert.ok(Math.abs(v-expected[i])<2e-7));
});
