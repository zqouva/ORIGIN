import test from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_JOINT, JointType, type RobotData } from '@/types';
import { buildMotion, defaultProfile } from './procedural';
import { readAnimation } from './animation';
const robot = { joints: { left_hip_pitch_joint: {...DEFAULT_JOINT, name: 'left_hip_pitch_joint', type: JointType.REVOLUTE, limit: {lower: -0.2, upper: 0.2} }, right_hip_pitch_joint: {...DEFAULT_JOINT, name:'right_hip_pitch_joint', type:JointType.REVOLUTE, limit: {lower:-1,upper:1}} } } as unknown as RobotData;
test('mapped procedural loop is deterministic, limited and persists', () => {
 const profile=defaultProfile(robot); const pose={left_hip_pitch_joint:0, right_hip_pitch_joint:0};
 const frames=buildMotion(robot,pose,profile,4);
 assert.equal(frames.length,5); assert.deepEqual(frames[0].pose,pose); assert.ok(Math.abs(frames[1].pose.left_hip_pitch_joint - 0.2) < 1e-10); assert.ok(frames[1].pose.right_hip_pitch_joint < 0);
 assert.deepEqual(readAnimation(JSON.stringify({version:1,frames,profile})).profile,profile);
 assert.throws(() => buildMotion(robot,pose,{...profile,rig:{...profile.rig,rightLeg:profile.rig.leftLeg}}),/only one/);
});
