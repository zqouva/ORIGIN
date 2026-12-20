import {test} from 'node:test';
import assert from 'node:assert/strict';
import {frictionCone} from './frictionCone';

test('friction cone value, gradient, and Hessian match finite differences',()=>{
  const config={coefficient:.7,regularization:25,gripperForce:2,hessianShift:0};
  const p:[number,number,number]=[3,-4,20], result=frictionCone(p,config), h=1e-4;
  assert.ok(Math.abs(result.value - (.7*22-Math.sqrt(50)))<1e-12);
  for(let i=0;i<3;i++) {
    const a=[...p] as typeof p,b=[...p] as typeof p; a[i]+=h;b[i]-=h;
    const fa=frictionCone(a,config),fb=frictionCone(b,config);
    assert.ok(Math.abs((fa.value-fb.value)/(2*h)-result.gradient[i])<1e-8);
    for(let j=0;j<3;j++) assert.ok(Math.abs((fa.gradient[j]-fb.gradient[j])/(2*h)-result.hessian[i][j])<1e-8);
  }
  assert.equal(frictionCone(p,{...config,hessianShift:.01}).hessian[2][2],-.01);
});
