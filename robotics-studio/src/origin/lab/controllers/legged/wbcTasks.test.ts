import {test} from 'node:test';
import assert from 'node:assert/strict';
import {assembleConstraints, weightedObjective} from './wbcTasks';

test('floating base, stance, friction and torque constraints use WBC variable layout',()=>{
  const nv=7, identity=Array.from({length:nv},(_,i)=>Array.from({length:nv},(_,j)=>Number(i===j)));
  const jacobian=Array.from({length:6},(_,i)=>Array.from({length:nv},(_,j)=>Number(i===j)));
  const zero=jacobian.map(row=>row.map(()=>0));
  const c=assembleConstraints({mass:identity,nonlinear:[0,0,9,0,0,0,2],jacobian,jacobianDot:zero,velocity:Array(nv).fill(0),contacts:[true,false],torqueLimits:[10],friction:.5});
  assert.equal(c.variables,14); assert.equal(c.a.length,13); assert.equal(c.d.length,7);
  assert.equal(c.a[0][0],1); assert.equal(c.a[0][7],-1); assert.equal(c.a[6][13],-1); assert.equal(c.b[2],-9);
  assert.equal(c.a[7][0],1); assert.equal(c.a[10][10],1);
  assert.deepEqual(c.d[2].slice(7,10),[0,0,-1]); assert.deepEqual(c.d[3].slice(7,10),[1,0,-.5]);
  assert.deepEqual(c.f.slice(0,2),[10,10]);
});

test('weighted least squares matches normal equations',()=>{
  const {h,g}=weightedObjective([{a:[[1,2],[0,1]],b:[3,4],weight:2}],2);
  assert.deepEqual(h,[[4,8],[8,20]]); assert.deepEqual(g,[-12,-40]);
  assert.throws(()=>weightedObjective([{a:[[1]],b:[2],weight:-1}],1));
});
