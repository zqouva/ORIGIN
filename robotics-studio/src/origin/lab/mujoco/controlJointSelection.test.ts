import {test} from 'node:test';
import assert from 'node:assert/strict';
import {selectControlJointIndices} from './controlJointSelection';

test('prioritizes both complete legs over earlier torso and arm joints', () => {
  const leg = ['left','right'].flatMap(s => ['hip_yaw','hip_roll','hip_pitch','knee','ankle_pitch','ankle_roll'].map(p => `${s}_${p}_joint`));
  const names = ['waist_yaw_joint','left_shoulder_joint',...leg,'left_toe_joint'];
  assert.deepEqual(selectControlJointIndices(names).map(i => names[i]),leg);
});
test('preserves model order if no full humanoid leg set exists', () => {
  const names = Array.from({length:15},(_,i)=>`joint_${i}`);
  assert.deepEqual(selectControlJointIndices(names),Array.from({length:12},(_,i)=>i));
  assert.deepEqual(selectControlJointIndices([]),[]);
  assert.deepEqual(selectControlJointIndices(names,2),[0,1]);
});
