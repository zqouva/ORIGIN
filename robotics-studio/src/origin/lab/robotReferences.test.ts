import assert from 'node:assert/strict';
import test from 'node:test';
import { DEFAULT_JOINT, DEFAULT_LINK, JointType, type RobotData } from '@/types';
import { createSingleComponentWorkspace } from '@/core/robot/canonicalWorkspace';
import { createAssemblySceneProjection } from '@/core/robot/assemblySceneProjection';
import { readReferences, snapshotRobot, validateJointTarget } from './robotReferences';
import { projectCodeTargets } from './projectCodeTargets';
import { driveCodeMotors } from './codeMotors';
import type { SimRobot } from './rapierPhysics';

const robot: RobotData = {name:'test',rootLinkId:'base',links:{base:{...structuredClone(DEFAULT_LINK),id:'base',name:'base'},tip:{...structuredClone(DEFAULT_LINK),id:'tip',name:'tip'}},joints:{hinge:{...structuredClone(DEFAULT_JOINT),id:'hinge',name:'hinge',type:JointType.REVOLUTE,parentLinkId:'base',childLinkId:'tip',angle:0.2,limit:{lower:-1,upper:1}}}};
test('references are bounded, scoped to a component, and expose real-part metadata', () => {
  const refs = readReferences(JSON.stringify({version:1,components:{rig:{joints:{hinge:{hardwareId:'motor-17',notes:'left arm'}},links:{}}}}));
  assert.equal(snapshotRobot(robot, refs, 'rig').joints[0].reference?.hardwareId, 'motor-17');
  assert.equal(snapshotRobot(robot, refs, 'other').joints[0].reference, null);
  assert.equal(readReferences('{bad').version, 1);
});
test('targets reject unknown, non-finite, out-of-limit and unsupported joints', () => {
  assert.equal(validateJointTarget(robot, 'hinge', .5).position, .5);
  for (const [id, value] of [['missing', 0], ['hinge', Infinity], ['hinge', 2]] as const) assert.throws(() => validateJointTarget(robot, id, value));
  const fixed = structuredClone(robot); fixed.joints.hinge.type = JointType.FIXED;
  assert.throws(() => validateJointTarget(fixed, 'hinge', 0));
});
test('assembly projection preserves ownership and Rapier receives a relative position target', () => {
  const projection = createAssemblySceneProjection(createSingleComponentWorkspace(robot, {componentId:'rig'}));
  const target = {hinge:{id:'hinge',name:'hinge',position:.5}};
  assert.deepEqual({...projectCodeTargets(projection, 'rig', target)}, {hinge:.5});
  assert.deepEqual({...projectCodeTargets(projection, 'other', target)}, {});
  assert.deepEqual({...projectCodeTargets(projection, 'rig', {hinge:{...target.hinge,name:'wrong'}})}, {});
  const calls: number[][] = [];
  const released: number[][] = [];
  const motor = {configureMotorPosition: (...args:number[]) => calls.push(args), configureMotorVelocity: (...args:number[]) => released.push(args), body1: () => ({wakeUp(){}}), body2: () => ({wakeUp(){}})};
  const simulation = {joints:new Map([['hinge',motor]]),bodies:new Map()} as unknown as SimRobot;
  const driven = new Set<string>();
  assert.equal(driveCodeMotors(simulation, robot, {hinge:.5}, driven), 1);
  assert.deepEqual(calls, [[.3,8,2]]);
  assert.equal(driveCodeMotors(simulation, robot, {hinge:4}, driven), 0);
  assert.deepEqual(released, [[0,0]]);
  assert.equal(calls.length, 1);
});
