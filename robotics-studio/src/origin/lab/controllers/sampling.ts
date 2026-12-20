import RAPIER from '@dimforge/rapier3d-compat';

export interface SamplingRequest {
  snapshot: Uint8Array;
  rootHandle: number;
  jointHandles: number[];
  targetSpeed: number;
  seed: number;
}
export interface SamplingResult { velocities: number[]; cost: number }

/**
 * A bounded, independent browser controller experiment. Each candidate is a
 * constant joint-velocity vector rolled out in a private Rapier world. This is
 * not DIAL-MPC's diffusion sampler or legged_control's NMPC/WBC implementation.
 */
export function sampleVelocities(request: SamplingRequest): SamplingResult {
  if (!Number.isFinite(request.targetSpeed) || Math.abs(request.targetSpeed) > 1 || request.jointHandles.length > 12 || !Number.isInteger(request.seed)) throw new Error('Invalid controller request.');
  let state = request.seed >>> 0;
  const random = () => { state = (Math.imul(state, 1664525) + 1013904223) >>> 0; return state / 0x100000000; };
  let best: SamplingResult | undefined;
  const dt = 1 / 120, steps = 18, samples = 8;
  for (let candidate = 0; candidate < samples; candidate++) {
    const velocities = request.jointHandles.map(() => candidate === 0 ? 0 : (random() * 2 - 1) * 0.6);
    const world = RAPIER.World.restoreSnapshot(request.snapshot);
    try {
      const root = world.getRigidBody(request.rootHandle);
      if (!root) throw new Error('Controller root not found.');
      const start = root.translation(), startX = start.x, startZ = start.z;
      request.jointHandles.forEach((handle, i) => {
        const joint = world.getImpulseJoint(handle);
        if (!(joint instanceof RAPIER.UnitImpulseJoint)) throw new Error('Controller joint not found.');
        joint.configureMotorVelocity(velocities[i], 1);
        joint.body1().wakeUp(); joint.body2().wakeUp();
      });
      for (let i = 0; i < steps; i++) world.step();
      const end = root.translation(), rotation = root.rotation();
      const forward = (end.x - startX) / (dt * steps);
      const tilt = Math.max(0, 2 * (rotation.x ** 2 + rotation.y ** 2));
      const effort = velocities.reduce((sum, value) => sum + value * value, 0);
      const cost = (forward - request.targetSpeed) ** 2 + 3 * Math.max(0, startZ - end.z) ** 2 + tilt + 0.01 * effort;
      if (Number.isFinite(cost) && (!best || cost < best.cost)) best = { velocities, cost };
    } finally { world.free(); }
  }
  if (!best) throw new Error('No finite controller rollout.');
  return best;
}
