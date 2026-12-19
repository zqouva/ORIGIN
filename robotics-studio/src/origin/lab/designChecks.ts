// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: preliminary robot model data checks
// @purpose: flag missing physics inputs without asserting physical validation
// @timestamp: 2026-12-06
import { GeometryType, JointType, type RobotData } from '@/types';

type Check = { subject: string; message: string };
export function checkRobotInputs(robot: RobotData): Check[] {
  const checks: Check[] = [];
  const links = Object.values(robot.links);
  if (!links.length) return [{ subject: 'Model', message: 'No links to inspect.' }];
  for (const link of links) {
    const subject = link.name || link.id;
    if (!link.inertial || !Number.isFinite(link.inertial.mass) || link.inertial.mass <= 0) {
      checks.push({ subject, message: 'Missing or non-positive mass.' });
    } else {
      const tensor = link.inertial.inertia;
      const { ixx: a, ixy: b, ixz: c, iyy: d, iyz: e, izz: f } = tensor ?? {};
      const values = [a, b, c, d, e, f];
      const determinant = (a ?? NaN) * ((d ?? NaN) * (f ?? NaN) - (e ?? NaN) ** 2) - (b ?? NaN) * ((b ?? NaN) * (f ?? NaN) - (c ?? NaN) * (e ?? NaN)) + (c ?? NaN) * ((b ?? NaN) * (e ?? NaN) - (c ?? NaN) * (d ?? NaN));
      if (!values.every(Number.isFinite) || !Number.isFinite(determinant) || (a ?? NaN) <= 0 || (a ?? NaN) * (d ?? NaN) - (b ?? NaN) ** 2 <= 0 || determinant <= 0) {
        checks.push({ subject, message: 'Inertia tensor is missing or not positive definite.' });
      }
    }
    const collisions = [link.collision, ...(link.collisionBodies ?? [])];
    if (!collisions.some((shape) => shape && shape.type !== GeometryType.NONE)) {
      checks.push({ subject, message: 'No collision geometry is defined.' });
    }
  }
  for (const joint of Object.values(robot.joints)) {
    const subject = joint.name || joint.id;
    if (!robot.links[joint.parentLinkId] || !robot.links[joint.childLinkId]) {
      checks.push({ subject, message: 'Joint references a missing link.' });
    }
    if (joint.type !== JointType.FIXED && (!Number.isFinite(joint.limit?.effort) || (joint.limit?.effort ?? 0) <= 0 || !Number.isFinite(joint.limit?.velocity) || (joint.limit?.velocity ?? 0) <= 0)) {
      checks.push({ subject, message: 'Missing positive effort or velocity limit.' });
    }
  }
  return checks;
}
