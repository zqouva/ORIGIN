import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_LINK, DEFAULT_JOINT, type RobotData } from '@/types';
import { createRapierSimulation } from '../rapierPhysics';
import { sampleVelocities } from './sampling';

test('sampling controller rolls out snapshots deterministically without mutating the live world', async () => {
  const base = { ...structuredClone(DEFAULT_LINK), id:'base', name:'base' };
  const arm = { ...structuredClone(DEFAULT_LINK), id:'arm', name:'arm' };
  const joint = { ...structuredClone(DEFAULT_JOINT), id:'joint', name:'joint', parentLinkId:'base', childLinkId:'arm' };
  const robot: RobotData = { name:'test', rootLinkId:'base', links:{base,arm}, joints:{joint} };
  const sim = await createRapierSimulation(robot);
  try {
    const before = sim.bodies.get('base')!.translation();
    const request = { snapshot:sim.world.takeSnapshot(), rootHandle:sim.bodies.get('base')!.handle, jointHandles:[sim.joints.get('joint')!.handle], targetSpeed:0.2, seed:42 };
    const one = sampleVelocities(request), two = sampleVelocities(request);
    assert.deepEqual(one, two);
    assert.equal(one.velocities.length, 1);
    assert.ok(Number.isFinite(one.cost) && Math.abs(one.velocities[0]) <= 0.6);
    assert.deepEqual(sim.bodies.get('base')!.translation(), before);
  } finally { sim.world.free(); }
});
