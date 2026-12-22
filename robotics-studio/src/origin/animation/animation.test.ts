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

test('retiming preserves poses, orders keys and never overwrites another key', async () => {
  const { retimeFrame } = await import('./animation');
  const frames = [{time: 0, pose: {elbow: 0}}, {time: 2, pose: {elbow: 1}}];
  const result = retimeFrame(frames, 2, 1);
  assert.deepEqual(result, [{time: 0, pose: {elbow: 0}}, {time: 1, pose: {elbow: 1}}]);
  assert.equal(frames[1].time, 2);
  assert.throws(() => retimeFrame(frames, 2, 0), /already exists/);
  assert.throws(() => retimeFrame(frames, 2, NaN), /Enter a time/);
  assert.throws(() => retimeFrame(frames, 3, 1), /Select a keyframe/);
});

test('editing a joint key preserves other channels and does not add missing keys', async () => {
  const { setKeyValue } = await import('./animation');
  const frames = [{time: 0, pose: { elbow: 0, knee: 2 }}, {time: 1, pose: { elbow: 1 }}];
  assert.deepEqual(setKeyValue(frames, 0, 'elbow', 0.5), [{time: 0, pose: {elbow: 0.5, knee: 2}}, frames[1]]);
  assert.equal(frames[0].pose.elbow, 0);
  assert.throws(() => setKeyValue(frames, 1, 'knee', 3), /keyed joint/);
  assert.throws(() => setKeyValue(frames, 0, 'elbow', Infinity), /finite/);
});

test('Blender cubic and bounce curves persist and control the outgoing pose segment', () => {
  const frames = [{time:0, pose:{joint:0}, interpolation:'cubic-in' as const}, {time:2, pose:{joint:8}}];
  assert.equal(interpolate(frames, 1).joint, 1);
  assert.equal(interpolate([{...frames[0],interpolation:'constant'},frames[1]], 1).joint, 0);
  assert.equal(interpolate([{...frames[0],interpolation:'constant'},frames[1]], 2).joint, 8);
  assert.equal(interpolate([{...frames[0],interpolation:'bounce-out'},frames[1]], 1).joint, 6.125);
  assert.deepEqual(readAnimation(JSON.stringify({version:1,frames})).frames, frames);
  assert.equal(readAnimation(JSON.stringify({version:1,frames:[{...frames[0],interpolation:'invalid'}]})).frames.length, 0);
});
