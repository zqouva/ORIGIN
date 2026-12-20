import {test} from 'node:test';
import assert from 'node:assert/strict';
import {ContactKalmanEstimator} from './contactEstimator';
const noise={imuPosition:.03,imuVelocity:.04,footProcess:.05,footPosition:.01,footVelocity:.02,footHeight:.03,footRadius:.02};
const input={dt:.02,accelerationWorld:[.1,-.2,0],contacts:[true,false],footPositionsRelativeWorld:[[.2,.1,-.46],[-.2,-.1,-.41]],footVelocitiesRelativeWorld:[[.1,-.05,0],[-.1,.05,-.02]],footHeights:[0,.02]};
test('contact estimator matches independent NumPy matrix fixture',()=>{
 const result=new ContactKalmanEstimator(2,noise).update(input);
 const expected=[-0.001383086062187142,-1.9086353185164796e-05,0.479500774756073,-0.09799999771417833,0.048999401985083235,0.00019987921120667718,0.19859705443096487,0.09997091665511924,-0.0003743908539119989,-0.1993911663187432,-0.09902977788282727,0.04181230208043829];
 [...result.position,...result.velocity,...result.footPositions.flat()].forEach((x,i)=>assert.ok(Math.abs(x-expected[i])<1e-9,`${i}: ${x} != ${expected[i]}`));
 const diag=[33.45590109211331,33.45590109211331,0.039570733347096584,0.019798058762224846,0.019798058762213747,0.01979805823830591,33.45920998243914,33.45920998243914,0.02975463668390003,33.787445273307775,33.787445273307775,0.7663511140347247];
 diag.forEach((x,i)=>assert.ok(Math.abs(result.covariance[i][i]-x)<1e-9));
});
test('estimator rejects invalid observations without modifying state',()=>{
 const a=new ContactKalmanEstimator(2,noise), b=new ContactKalmanEstimator(2,noise);
 assert.throws(()=>a.update({...input,dt:0}),/Invalid/);
 assert.deepEqual(a.update(input),b.update(input));
 assert.throws(()=>new ContactKalmanEstimator(2,{...noise,footPosition:0}),/Invalid/);
});
