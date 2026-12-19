import test from 'node:test';
import assert from 'node:assert/strict';
import { interpolate, readAnimation, capturePose } from './animation';
import { DEFAULT_JOINT, JointType, type RobotData } from '@/types';

test('animation interpolates keyed poses and clamps endpoints', () => {
  const frames = [{time: 0, pose: {elbow: 0}}, {time: 2, pose: {elbow: 1}}];
  assert.deepEqual(interpolate(frames, -1), {elbow: 0});
  assert.deepEqual(interpolate(frames, 1), {elbow: 0.5});
  assert.deepEqual(interpolate(frames, 3), {elbow: 1});
  assert.ok(Math.abs(interpolate([{ time: 0, pose: {} }, { time: 2, pose: {elbow: 1} }], 1, {elbow: 0.2}).elbow - 0.6) < 1e-12);
  assert.deepEqual(readAnimation(JSON.stringify({version:1,frames})).frames, frames);
  assert.deepEqual(readAnimation('{"version":1,"frames":[{"time":-1,"pose":{}}]}').frames, []);
  assert.deepEqual(readAnimation('{"version":1,"frames":[{"time":0,"pose":{"a":null}}]}').frames, []);
});

test('capture includes only single axis joints and uses the current motion', () => {
  const robot = { joints: { elbow: {...DEFAULT_JOINT, type:JointType.REVOLUTE}, locked: {...DEFAULT_JOINT, type:JointType.FIXED} } } as unknown as RobotData;
  assert.deepEqual(capturePose(robot, {elbow:{angle: 0.6}}), {elbow: 0.6});
});
