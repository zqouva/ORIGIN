// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: articulated constraint engine integration tests
// @purpose: verify model transforms, limits, floor contact and rejection paths
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import RAPIER from '@dimforge/rapier3d-compat';
import { DEFAULT_LINK, DEFAULT_JOINT, GeometryType, JointType, type RobotData } from '@/types';
import { createRapierSimulation, createRapierSimulationWithAssets } from './rapierPhysics';

function twoLinkRobot(type = JointType.REVOLUTE): RobotData {
  const base = { ...structuredClone(DEFAULT_LINK), id: 'base', name: 'base' };
  const arm = { ...structuredClone(DEFAULT_LINK), id: 'arm', name: 'arm' };
  const joint = { ...structuredClone(DEFAULT_JOINT), id: 'joint', name: 'joint', parentLinkId: 'base', childLinkId: 'arm', type };
  return { name: 'two links', rootLinkId: 'base', links: { base, arm }, joints: { joint } };
}

test('limits a revolute joint from a nonzero starting angle', async () => {
  const robot = twoLinkRobot(); robot.joints.joint.angle = 0.3; robot.joints.joint.limit = { lower: -0.2, upper: 0.4, effort: 1, velocity: 1 };
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    const motor = sim.joints.get('joint')!; motor.configureMotorVelocity(1, 1);
    for (let i = 0; i < 480; i++) sim.world.step();
    const q = sim.bodies.get('arm')!.rotation();
    const finalAngle = 0.3 + 2 * Math.atan2(q.z, q.w);
    assert.ok(Math.abs(finalAngle - 0.4) < 0.03, `actual: ${finalAngle}`);
    motor.configureMotorVelocity(-1, 1); sim.bodies.get('arm')!.wakeUp();
    for (let i = 0; i < 480; i++) sim.world.step();
    const q2 = sim.bodies.get('arm')!.rotation();
    const finalAngle2 = 0.3 + 2 * Math.atan2(q2.z, q2.w);
    assert.ok(Math.abs(finalAngle2 + 0.2) < 0.03, `actual: ${finalAngle2}`);
  } finally { sim.world.free(); }
});

test('supports prismatic motion and upper and lower travel limits', async () => {
  const robot = twoLinkRobot(JointType.PRISMATIC); robot.joints.joint.angle = 0.2; robot.joints.joint.limit = { lower: -0.1, upper: 0.3, effort: 1, velocity: 1 };
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    sim.bodies.get('arm')!.setGravityScale(0, true);
    const motor = sim.joints.get('joint')!; motor.configureMotorVelocity(1, 1);
    for (let i = 0; i < 480; i++) sim.world.step();
    const relativeZ = sim.bodies.get('arm')!.translation().z - sim.bodies.get('base')!.translation().z - 0.5;
    assert.ok(Math.abs(relativeZ - 0.3) < 0.03, `actual: ${relativeZ}`);
    motor.configureMotorVelocity(-1, 1); sim.bodies.get('arm')!.wakeUp();
    for (let i = 0; i < 480; i++) sim.world.step();
    const relativeZ2 = sim.bodies.get('arm')!.translation().z - sim.bodies.get('base')!.translation().z - 0.5;
    assert.ok(Math.abs(relativeZ2 + 0.1) < 0.03, `actual: ${relativeZ2}`);
  } finally { sim.world.free(); }
});

test('respects a rotated joint frame when driving a limited hinge', async () => {
  const robot = twoLinkRobot(); robot.joints.joint.origin.rpy.p = Math.PI / 2;
  robot.joints.joint.limit = { lower: -0.2, upper: 0.2, effort: 1, velocity: 1 };
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    sim.joints.get('joint')!.configureMotorVelocity(1, 1);
    for (let i = 0; i < 360; i++) sim.world.step();
    const q = sim.bodies.get('arm')!.rotation();
    assert.ok(Math.abs(2 * Math.atan2(q.x, q.w) - 0.2) < 0.03, `quaternion: ${JSON.stringify(q)}`);
  } finally { sim.world.free(); }
});

test('rejects unsupported and invalid joint definitions', async () => {
  const robot = twoLinkRobot(JointType.PLANAR);
  await assert.rejects(createRapierSimulation(robot), /not supported/);
  robot.joints.joint.type = JointType.REVOLUTE; robot.joints.joint.limit = { lower: 1, upper: -1 };
  await assert.rejects(createRapierSimulation(robot), /valid lower and upper/);
});


test('supports ball joints with a shared anchor', async () => {
  const robot = twoLinkRobot(JointType.BALL); robot.joints.joint.limit = undefined;
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    sim.bodies.get('arm')!.setAngvel({ x: 1, y: 0, z: 0 }, true);
    for (let i = 0; i < 120; i++) sim.world.step();
    assert.equal(sim.joints.size, 0);
    const q = sim.bodies.get('arm')!.rotation();
    assert.ok(Math.abs(q.x) > 0.05);
  } finally { sim.world.free(); }
});

test('simulates a model falling into floor contact', async () => {
  const robot = twoLinkRobot(); robot.joints = {}; delete robot.links.arm;
  const sim = await createRapierSimulation(robot);
  try {
    let touched = false;
    for (let i = 0; i < 400; i++) { sim.world.step(); sim.world.contactPairsWith(sim.floor, () => { touched = true; }); }
    assert.equal(touched, true);
    assert.ok(sim.bodies.get('base')!.translation().z > 0);
  } finally { sim.world.free(); }
});

test('loads a workspace STL as a convex collider and reaches floor contact', async () => {
  const robot = twoLinkRobot(); robot.joints = {}; delete robot.links.arm;
  const shape = robot.links.base.collision; shape.type = GeometryType.MESH; shape.meshPath = 'part.stl'; shape.dimensions = { x: 1, y: 1, z: 1 };
  const stl = 'solid tetra\nfacet normal 0 0 -1\nouter loop\nvertex 0 0 0\nvertex 0 1 0\nvertex 1 0 0\nendloop\nendfacet\nfacet normal 0 -1 0\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 0 1\nendloop\nendfacet\nfacet normal -1 0 0\nouter loop\nvertex 0 0 0\nvertex 0 0 1\nvertex 0 1 0\nendloop\nendfacet\nfacet normal 1 1 1\nouter loop\nvertex 1 0 0\nvertex 0 1 0\nvertex 0 0 1\nendloop\nendfacet\nendsolid tetra';
  const sim = await createRapierSimulationWithAssets(robot, { 'robot/part.stl': 'data:application/octet-stream,' + encodeURIComponent(stl) }, 'robot/model.urdf');
  try {
    assert.ok(sim.shapes[0].meshHull);
    let touched = false;
    for (let i = 0; i < 360; i++) { sim.world.step(); sim.world.contactPairsWith(sim.floor, () => { touched = true; }); }
    assert.equal(touched, true);
  } finally { sim.world.free(); }
});

test('requires representable revolute limits and accepts unbounded continuous joints', async () => {
  const robot = twoLinkRobot(); robot.joints.joint.limit = { lower: -4, upper: 4 };
  await assert.rejects(createRapierSimulation(robot), /±π/);
  robot.joints.joint.type = JointType.CONTINUOUS; robot.joints.joint.limit = undefined;
  const sim = await createRapierSimulation(robot);
  try { assert.equal(sim.joints.get('joint')!.limitsEnabled(), false); } finally { sim.world.free(); }
});


test('preserves fixed offsets and rotated axes in a multi-link chain', async () => {
  const robot = twoLinkRobot(JointType.FIXED);
  robot.joints.joint.origin.rpy.p = Math.PI / 2;
  robot.links.tip = { ...structuredClone(DEFAULT_LINK), id: 'tip', name: 'tip' };
  robot.joints.second = { ...structuredClone(DEFAULT_JOINT), id: 'second', name: 'second', parentLinkId: 'arm', childLinkId: 'tip', limit: { lower: -0.2, upper: 0.2 } };
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    sim.joints.get('second')!.configureMotorVelocity(1, 1);
    for (let i = 0; i < 360; i++) sim.world.step();
    const arm = sim.bodies.get('arm')!, tip = sim.bodies.get('tip')!;
    const p = arm.translation(), q = arm.rotation(), t = tip.translation(), tq = tip.rotation();
    assert.ok(Math.abs(p.x) < 0.02 && Math.abs(p.z - 1.5) < 0.02, JSON.stringify(p));
    assert.ok(Math.abs(q.x) < 0.02 && Math.abs(q.y) < 0.02 && Math.abs(q.z) < 0.02, JSON.stringify(q));
    assert.ok(Math.abs(t.x - 0.5) < 0.03 && Math.abs(t.z - 1.5) < 0.03, JSON.stringify(t));
    assert.ok(Math.abs(2 * Math.atan2(tq.x, tq.w) - 0.2) < 0.04, JSON.stringify(tq));
  } finally { sim.world.free(); }
});

test('rejects ball position limits and USD-specific joint definitions', async () => {
  const robot = twoLinkRobot(JointType.BALL);
  await assert.rejects(createRapierSimulation(robot), /ball-joint position limits/);
  robot.joints.joint.limit = undefined;
  robot.joints.joint.usdPhysics = { limitAxes: { rotX: { low: -1, high: 1 } } };
  await assert.rejects(createRapierSimulation(robot), /USD-specific/);
});

test('animation targets actually drive a virtual hinge', async () => {
  const { driveAnimationMotors } = await import('./animationMotors');
  const robot = twoLinkRobot();
  robot.joints.joint.limit = { lower: -0.5, upper: 0.5 };
  const sim = await createRapierSimulation(robot);
  try {
    sim.bodies.get('base')!.setBodyType(RAPIER.RigidBodyType.Fixed, true);
    sim.bodies.get('arm')!.setGravityScale(0, true);
    const animation = { version: 1 as const, frames: [{ time: 0, pose: {joint: 0.35} }, {time: 1, pose: {joint: 0.35}}] };
    for (let i = 0; i < 360; i++) { driveAnimationMotors(sim, robot, animation, i / 120); sim.world.step(); }
    const q = sim.bodies.get('arm')!.rotation();
    assert.ok(Math.abs(2 * Math.atan2(q.z, q.w) - 0.35) < 0.08, JSON.stringify(q));
  } finally { sim.world.free(); }
});

test('keeps mass on collisionless links and omits inertialess fixed leaf frames', async () => {
  const robot = twoLinkRobot(JointType.FIXED);
  robot.links.base.collision.type = GeometryType.NONE;
  robot.links.sensor = { ...structuredClone(DEFAULT_LINK), id:'sensor', name:'sensor', collision:{...structuredClone(DEFAULT_LINK.collision), type:GeometryType.NONE}, inertial:undefined };
  robot.joints.sensorJoint = {...structuredClone(DEFAULT_JOINT), id:'sensorJoint', name:'sensorJoint', type:JointType.FIXED, parentLinkId:'base', childLinkId:'sensor'};
  const sim = await createRapierSimulation(robot);
  try {
    sim.world.step();
    assert.ok(Math.abs(sim.bodies.get('base')!.mass() - 1) < 1e-6);
    assert.equal(sim.bodies.has('sensor'), false);
    assert.ok(sim.warnings.some(w => w.includes('sensor')));
    assert.ok(sim.warnings.some(w => w.includes('base')));
  } finally { sim.world.free(); }
});

test('combat spawns independent robots in one world and reports real contact', async () => {
  const { robotsTouching } = await import('./rapierPhysics');
  const robot = twoLinkRobot(); robot.joints = {}; delete robot.links.arm;
  robot.links.base.collision.type = GeometryType.SPHERE;
  robot.links.base.collision.dimensions = { x: 0.15, y: 0.15, z: 0.15 };
  const sim = await createRapierSimulation(robot, new Map(), true);
  try {
    assert.ok(sim.opponent);
    const a = sim.bodies.get('base')!, b = sim.opponent!.bodies.get('base')!;
    assert.notEqual(a.handle, b.handle);
    sim.world.step(); assert.equal(robotsTouching(sim), false);
    a.setTranslation({ x: -0.12, y: 0, z: 1 }, true);
    b.setTranslation({ x: 0.12, y: 0, z: 1 }, true);
    sim.world.step(); assert.equal(robotsTouching(sim), true);
    assert.equal(sim.shapes.filter(s => s.side === 'opponent').length, 1);
  } finally { sim.world.free(); }
});

test('free fall approximately follows gravity before floor contact', async () => {
  const robot = twoLinkRobot(); robot.joints = {}; delete robot.links.arm;
  robot.links.base.collision.type = GeometryType.SPHERE;
  robot.links.base.collision.dimensions = { x: 0.1, y: 0.1, z: 0.1 };
  const sim = await createRapierSimulation(robot);
  try {
    const body = sim.bodies.get('base')!;
    for (let i = 0; i < 30; i++) sim.world.step();
    const elapsed = 30 / 120;
    assert.ok(Math.abs(body.translation().z - (1 - 0.5 * 9.81 * elapsed ** 2)) < 0.02);
    assert.ok(Math.abs(body.linvel().z + 9.81 * elapsed) < 0.05);
  } finally { sim.world.free(); }
});

test('a falling box settles on the floor and friction reduces sliding speed', async () => {
  const robot = twoLinkRobot(); robot.joints = {}; delete robot.links.arm;
  robot.links.base.collision.type = GeometryType.BOX;
  robot.links.base.collision.dimensions = { x: 0.4, y: 0.4, z: 0.4 };
  const sim = await createRapierSimulation(robot);
  try {
    const body = sim.bodies.get('base')!;
    for (let i = 0; i < 480; i++) sim.world.step();
    assert.ok(Math.abs(body.translation().z - 0.2) < 0.03, `rest height: ${body.translation().z}`);
    body.setLinvel({ x: 1, y: 0, z: 0 }, true);
    for (let i = 0; i < 240; i++) sim.world.step();
    assert.ok(Math.abs(body.linvel().x) < 0.2, `sliding speed: ${body.linvel().x}`);
    assert.ok(Math.abs(body.translation().z - 0.2) < 0.04);
  } finally { sim.world.free(); }
});
