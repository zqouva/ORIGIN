// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: articulated 3D robot physics with supported joint constraints
// @purpose: simulate robot model contacts and virtual joint limits without hardware access
// @timestamp: 2026-12-06
import RAPIER from '@dimforge/rapier3d-compat';
import * as THREE from 'three';
import { GeometryType, JointType, type RobotData, type UrdfOrigin, type UrdfVisual } from '@/types';
import { loadRobotMeshHulls } from './meshAssets';
import type { MeshHull } from './meshHull';

type SimShape = { side: 'player' | 'opponent'; body: RAPIER.RigidBody; shape: UrdfVisual; offset: THREE.Vector3; rotation: THREE.Quaternion; meshHull?: MeshHull };
export type SimRobot = { bodies: Map<string, RAPIER.RigidBody>; joints: Map<string, RAPIER.UnitImpulseJoint> };
export type RapierSimulation = { opponent?: SimRobot; world: RAPIER.World; bodies: Map<string, RAPIER.RigidBody>; joints: Map<string, RAPIER.UnitImpulseJoint>; shapes: SimShape[]; floor: RAPIER.Collider; time: number; warnings: string[] };
const identity = new THREE.Quaternion();
let init: Promise<void> | undefined;
function originTransform(origin?: UrdfOrigin) {
  const p = origin?.xyz ?? { x: 0, y: 0, z: 0 }, r = origin?.rpy ?? { r: 0, p: 0, y: 0 }, q = origin?.quatXyzw;
  if (![p.x, p.y, p.z, r.r, r.p, r.y, ...(q ? [q.x, q.y, q.z, q.w] : [])].every(Number.isFinite)) throw new Error('Invalid model transform.');
  const rotation = q ? new THREE.Quaternion(q.x, q.y, q.z, q.w) : new THREE.Quaternion().setFromEuler(new THREE.Euler(r.r, r.p, r.y, 'ZYX'));
  if (rotation.lengthSq() < 1e-12) throw new Error('Invalid zero rotation quaternion.');
  return { position: new THREE.Vector3(p.x, p.y, p.z), rotation: rotation.normalize() };
}
function createCollider(geometry: UrdfVisual, hull?: MeshHull) {
  const d = geometry.dimensions, positive = (...values: number[]) => values.every((v) => Number.isFinite(v) && v >= 0.001 && v <= 10);
  if (hull) {
    const result = RAPIER.ColliderDesc.convexHull(new Float32Array(hull.vertices));
    if (!result) throw new Error('Could not create a convex mesh collider.');
    return { collider: result, orientation: identity.clone() };
  }
  if (geometry.type === GeometryType.BOX && positive(d.x, d.y, d.z)) return { collider: RAPIER.ColliderDesc.cuboid(d.x / 2, d.y / 2, d.z / 2), orientation: identity.clone() };
  if (geometry.type === GeometryType.SPHERE && positive(d.x)) return { collider: RAPIER.ColliderDesc.ball(d.x), orientation: identity.clone() };
  if (geometry.type === GeometryType.CYLINDER && positive(d.x, d.y)) return { collider: RAPIER.ColliderDesc.cylinder(d.y / 2, d.x), orientation: new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1, 0, 0), Math.PI / 2) };
  throw new Error(`Unsupported or invalid collision geometry: ${geometry.type}.`);
}
export async function createRapierSimulation(robot: RobotData, hulls = new Map<UrdfVisual, MeshHull>(), combat = false): Promise<RapierSimulation> {
  init ??= RAPIER.init();
  await init;
  const allLinks = Object.values(robot.links), allJoints = Object.values(robot.joints);
  // A fixed, massless sensor frame with no children contributes nothing to dynamics.
  const omitted = new Set(allLinks.filter(link => {
    const parents = allJoints.filter(j => j.childLinkId === link.id);
    const hasShape = [link.collision, ...(link.collisionBodies ?? [])].some(g => g && g.type !== GeometryType.NONE);
    return link.id !== robot.rootLinkId && !link.inertial && !hasShape && parents.length === 1 && parents[0].type === JointType.FIXED && !allJoints.some(j => j.parentLinkId === link.id);
  }).map(link => link.id));
  const links = allLinks.filter(link => !omitted.has(link.id));
  const joints = allJoints.filter(j => !omitted.has(j.childLinkId));
  const warnings = [...omitted].map(id => `Omitted massless fixed sensor frame ${id}.`);
  if (!links.length || links.length > 60 || !robot.links[robot.rootLinkId]) throw new Error('A connected robot with 1–60 links and a root is required.');
  if (robot.closedLoopConstraints?.length) throw new Error('Closed-loop constraints are not supported.');
  const incoming = new Set<string>(), children = new Map<string, typeof joints>();
  for (const j of joints) {
    if (!robot.links[j.parentLinkId] || !robot.links[j.childLinkId] || incoming.has(j.childLinkId)) throw new Error(`Joint ${j.name} has invalid or duplicate child links.`);
    if (![JointType.FIXED, JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC, JointType.BALL].includes(j.type)) throw new Error(`Joint ${j.name}: ${j.type} joints are not supported.`);
    if (j.mimic) throw new Error(`Joint ${j.name}: mimic joints are not supported.`);
    if (j.usdPhysics && Object.keys(j.usdPhysics).length) throw new Error(`Joint ${j.name}: USD-specific joint frames and drives are not supported.`);
    if (j.type === JointType.BALL && (j.limit?.lower != null || j.limit?.upper != null)) throw new Error(`Joint ${j.name}: ball-joint position limits are not supported.`);
    if ((j.type === JointType.REVOLUTE || j.type === JointType.PRISMATIC) && (!Number.isFinite(j.limit?.lower) || !Number.isFinite(j.limit?.upper) || j.limit!.lower! > j.limit!.upper!)) throw new Error(`Joint ${j.name}: valid lower and upper limits are required.`);
    if ((j.type === JointType.REVOLUTE || j.type === JointType.PRISMATIC) && ((j.angle ?? 0) < j.limit!.lower! || (j.angle ?? 0) > j.limit!.upper!)) throw new Error(`Joint ${j.name}: initial position is outside its limits.`);
    if (j.type === JointType.REVOLUTE && (j.limit!.lower! - (j.angle ?? 0) < -Math.PI || j.limit!.upper! - (j.angle ?? 0) > Math.PI)) throw new Error(`Joint ${j.name}: this simulator requires revolute limits within ±π of its initial pose.`);
    incoming.add(j.childLinkId); const list = children.get(j.parentLinkId) ?? []; list.push(j); children.set(j.parentLinkId, list);
  }
  if (incoming.has(robot.rootLinkId)) throw new Error('The root cannot have a parent joint.');
  const world = new RAPIER.World({ x: 0, y: 0, z: -9.81 }); world.timestep = 1 / 120; world.numSolverIterations = 8;
  try {
    const floorBody = world.createRigidBody(RAPIER.RigidBodyDesc.fixed().setTranslation(0, 0, -0.05));
    const floor = world.createCollider(RAPIER.ColliderDesc.cuboid(50, 50, 0.05).setFriction(0.5).setFrictionCombineRule(RAPIER.CoefficientCombineRule.Min), floorBody);
    const shapes: SimShape[] = [];
    const rigs: SimRobot[] = [];
    for (let side = 0; side < (combat ? 2 : 1); side++) {
    const bodies = new Map<string, RAPIER.RigidBody>(), motors = new Map<string, RAPIER.UnitImpulseJoint>();
    const poses = new Map<string, { position: THREE.Vector3; rotation: THREE.Quaternion }>();
    const queue = [{ id: robot.rootLinkId, position: new THREE.Vector3(combat ? (side === 0 ? -0.65 : 0.65) : 0, 0, 1), rotation: side === 1 ? new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), Math.PI) : identity.clone() }];
    while (queue.length) {
      const item = queue.shift()!;
      if (poses.has(item.id)) throw new Error('Robot link graph contains a cycle.');
      poses.set(item.id, item);
      const link = robot.links[item.id], mass = link.inertial?.mass;
      if (!Number.isFinite(mass) || (mass ?? 0) < 0.001 || (mass ?? 0) > 500) throw new Error(`Link ${link.name}: mass must be between 0.001 and 500 kg.`);
      const geometries = [link.collision, ...(link.collisionBodies ?? [])].filter((g) => g && g.type !== GeometryType.NONE);
      if (geometries.length > 20) throw new Error(`Link ${link.name}: at most 20 collision shapes are supported.`);
      const desc = RAPIER.RigidBodyDesc.dynamic().setCcdEnabled(true).setTranslation(item.position.x, item.position.y, item.position.z);
      if (!geometries.length) {
        // Preserve the link's mass without inventing a contact collider. Its inertia
        // is an explicit spherical approximation until full tensor support exists.
        const com = originTransform(link.inertial?.origin).position;
        const inertia = Math.max(1e-8, 0.4 * mass! * 0.05 ** 2);
        desc.setAdditionalMassProperties(mass!, com, { x: inertia, y: inertia, z: inertia }, identity);
        warnings.push(`Link ${link.name}: no collision shape; inertia approximated.`);
      }
      const body = world.createRigidBody(desc); bodies.set(item.id, body);
      for (const geometry of geometries) {
        const hull = hulls.get(geometry), converted = createCollider(geometry, hull), local = originTransform(geometry.origin);
        if (hull) local.position.add(hull.center.clone().applyQuaternion(local.rotation));
        const offset = local.position.applyQuaternion(item.rotation), rotation = item.rotation.clone().multiply(local.rotation).multiply(converted.orientation);
        world.createCollider(converted.collider.setTranslation(offset.x, offset.y, offset.z).setRotation(rotation).setMass(mass! / geometries.length).setFriction(0.5), body);
        shapes.push({ side: side === 0 ? 'player' : 'opponent', body, shape: geometry, offset, rotation, meshHull: hull });
      }
      for (const j of children.get(item.id) ?? []) {
        const t = originTransform(j.origin), axis = new THREE.Vector3(j.axis?.x ?? 1, j.axis?.y ?? 0, j.axis?.z ?? 0), value = j.angle ?? 0;
        if (![axis.x, axis.y, axis.z, value].every(Number.isFinite) || ([JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(j.type) && axis.lengthSq() < 1e-12)) throw new Error(`Joint ${j.name}: invalid axis or position.`);
        if (axis.lengthSq()) axis.normalize();
        const motion = new THREE.Quaternion();
        if (j.type === JointType.REVOLUTE || j.type === JointType.CONTINUOUS) motion.setFromAxisAngle(axis, value);
        if (j.type === JointType.BALL && j.quaternion) {
          const q = j.quaternion;
          if (![q.x, q.y, q.z, q.w].every(Number.isFinite)) throw new Error(`Joint ${j.name}: invalid ball quaternion.`);
          motion.set(q.x, q.y, q.z, q.w);
          if (motion.lengthSq() < 1e-12) throw new Error(`Joint ${j.name}: invalid ball quaternion.`);
          motion.normalize();
        }
        const offset = t.position.clone();
        if (j.type === JointType.PRISMATIC) offset.add(axis.clone().multiplyScalar(value).applyQuaternion(t.rotation));
        queue.push({ id: j.childLinkId, position: item.position.clone().add(offset.applyQuaternion(item.rotation)), rotation: item.rotation.clone().multiply(t.rotation).multiply(motion) });
      }
    }
    if (poses.size !== links.length) throw new Error('Robot graph must be a single connected tree.');
    for (const j of joints) {
      const parent = bodies.get(j.parentLinkId)!, child = bodies.get(j.childLinkId)!, pose = poses.get(j.parentLinkId)!, t = originTransform(j.origin);
      const anchor1 = t.position.applyQuaternion(pose.rotation), anchor2 = new THREE.Vector3();
      if (j.type === JointType.FIXED) {
        const constraint = world.createImpulseJoint(RAPIER.JointData.fixed(anchor1, identity, anchor2, identity), parent, child, true); constraint.setContactsEnabled(false);
      } else if (j.type === JointType.BALL) {
        const constraint = world.createImpulseJoint(RAPIER.JointData.spherical(anchor1, anchor2), parent, child, true); constraint.setContactsEnabled(false);
      } else {
        const axis = new THREE.Vector3(j.axis?.x ?? 1, j.axis?.y ?? 0, j.axis?.z ?? 0).normalize().applyQuaternion(t.rotation).applyQuaternion(pose.rotation);
        const descriptor = j.type === JointType.PRISMATIC ? RAPIER.JointData.prismatic(anchor1, anchor2, axis) : RAPIER.JointData.revolute(anchor1, anchor2, axis);
        const constraint = world.createImpulseJoint(descriptor, parent, child, true) as RAPIER.UnitImpulseJoint; constraint.setContactsEnabled(false);
        if (j.type === JointType.REVOLUTE) constraint.setLimits(j.limit!.lower! - (j.angle ?? 0), j.limit!.upper! - (j.angle ?? 0));
        if (j.type === JointType.PRISMATIC) constraint.setLimits(j.limit!.lower!, j.limit!.upper!);
        motors.set(j.id, constraint);
      }
    }
    rigs.push({ bodies, joints: motors });
    }
    return { world, ...rigs[0], opponent: rigs[1], shapes, floor, time: 0, warnings: [...warnings, 'Virtual only; mass is distributed over collision shapes, authored inertia and actuator effort are not modeled. Limits are numerical constraints, not safety guarantees.'] };
  } catch (error) { world.free(); throw error; }
}
export async function createRapierSimulationWithAssets(robot: RobotData, assets: Record<string, string>, sourceFile: string | null, combat = false): Promise<RapierSimulation> {
  return createRapierSimulation(robot, await loadRobotMeshHulls(robot, assets, sourceFile), combat);
}

/** True only when colliders on opposing virtual robots have a contact manifold. */
export function robotsTouching(sim: RapierSimulation): boolean {
  if (!sim.opponent) return false;
  const opponents = new Set([...sim.opponent.bodies.values()].map(body => body.handle));
  let touching = false;
  for (const body of sim.bodies.values()) for (let i = 0; i < body.numColliders(); i++) {
    const collider = body.collider(i);
    sim.world.contactPairsWith(collider, other => {
      if (!opponents.has(other.parent()?.handle ?? -1)) return;
      sim.world.contactPair(collider, other, manifold => { if (manifold.numContacts() > 0 || manifold.numSolverContacts() > 0) touching = true; });
    });
  }
  return touching;
}
