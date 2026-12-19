// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: robot model data-check tests
// @purpose: detect missing physical inputs and broken references
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_LINK, DEFAULT_JOINT, GeometryType, JointType, type RobotData } from '@/types';
import { checkRobotInputs } from './designChecks';

test('flags absent physical inputs and missing joint references', () => {
  const robot: RobotData = {
    name: 'draft', rootLinkId: 'base',
    links: { base: { ...structuredClone(DEFAULT_LINK), id: 'base', name: 'base', inertial: undefined, collision: { ...structuredClone(DEFAULT_LINK.collision), type: GeometryType.NONE } } },
    joints: { j: { ...structuredClone(DEFAULT_JOINT), id: 'j', name: 'joint', type: JointType.REVOLUTE, parentLinkId: 'base', childLinkId: 'missing', limit: undefined } },
  };
  const messages = checkRobotInputs(robot).map((check) => check.message);
  assert.ok(messages.some((message) => message.includes('mass')));
  assert.ok(messages.some((message) => message.includes('collision')));
  assert.ok(messages.some((message) => message.includes('missing link')));
  assert.ok(messages.some((message) => message.includes('effort')));
});

test('checks valid mass, positive definite inertia and collision presence', () => {
  const link = { ...structuredClone(DEFAULT_LINK), id: 'base', name: 'base',
    inertial: { mass: 1, inertia: { ixx: 1, ixy: 0, ixz: 0, iyy: 1, iyz: 0, izz: 1 } },
    collision: { ...structuredClone(DEFAULT_LINK.collision), type: GeometryType.BOX } };
  const robot: RobotData = { name: 'draft', rootLinkId: 'base', links: { base: link }, joints: {} };
  assert.deepEqual(checkRobotInputs(robot), []);
  link.inertial.inertia.ixx = -1;
  assert.ok(checkRobotInputs(robot).some((check) => check.message.includes('positive definite')));
});
