import RAPIER from '@dimforge/rapier3d-compat';
import {diffusionScales, reverseOnce, shiftNodes, type Trajectory} from './reverse';

export interface DialJoint {handle: number; lower: number; upper: number; neutral: number}
export interface DialRequest {snapshot: Uint8Array; rootHandle: number; joints: DialJoint[]; targetSpeed: number; seed: number}
export interface DialResult {positions: number[]; cost: number; mean: Trajectory}
const HORIZON = 4, NODES = 3, SAMPLES = 3, ITERATIONS = 2, STEPS_PER_CONTROL = 1;

/** DIAL reverse optimization with a reduced Rapier position-motor rollout.
 * Neither the dynamics, reward, nor action semantics match upstream Brax torque environments. */
export function planDial(request: DialRequest, previous?: Trajectory): DialResult {
  if (!request.joints.length || request.joints.length > 12 || !Number.isFinite(request.targetSpeed) || Math.abs(request.targetSpeed) > 1 || !Number.isInteger(request.seed) || request.joints.some(j => ![j.handle,j.lower,j.upper,j.neutral].every(Number.isFinite) || j.lower >= j.upper || j.neutral < j.lower || j.neutral > j.upper)) throw new Error('Invalid DIAL rollout input.');
  const map = (value: number, joint: DialJoint) => joint.lower + (Math.max(-1, Math.min(1, value)) + 1) * (joint.upper - joint.lower) / 2;
  const initial = request.joints.map(j => Math.max(-1, Math.min(1, 2 * (j.neutral-j.lower)/(j.upper-j.lower)-1)));
  let mean = previous && previous.length === NODES && previous.every(row => row.length === request.joints.length && row.every(Number.isFinite)) ? shiftNodes(previous, HORIZON) : Array.from({length:NODES}, () => [...initial]);
  let state = request.seed >>> 0, spare: number | undefined;
  const uniform = () => ((state = (Math.imul(state, 1664525) + 1013904223) >>> 0) + 1) / 4294967297;
  const normal = () => { if (spare !== undefined) { const v = spare; spare = undefined; return v; } const r = Math.sqrt(-2 * Math.log(uniform())), t = 2 * Math.PI * uniform(); spare = r * Math.sin(t); return r * Math.cos(t); };
  const evaluate = (actions: Trajectory) => {
    const world = RAPIER.World.restoreSnapshot(request.snapshot);
    try {
      const root = world.getRigidBody(request.rootHandle);
      if (!root) throw new Error('Controller root not found.');
      const joints = request.joints.map(j => { const constraint = world.getImpulseJoint(j.handle); if (!(constraint instanceof RAPIER.UnitImpulseJoint)) throw new Error('Controller joint not found.'); return constraint; });
      const start = root.translation(), startX = start.x, startZ = start.z;
      let effort = 0;
      for (const action of actions) {
        joints.forEach((joint,i) => { const target=map(action[i],request.joints[i]); joint.configureMotorPosition(target,8,2); joint.body1().wakeUp(); joint.body2().wakeUp(); effort += (action[i]-initial[i]) ** 2; });
        for (let i=0;i<STEPS_PER_CONTROL;i++) world.step();
      }
      const end = root.translation(), q = root.rotation(), forward = (end.x-startX)/(actions.length*STEPS_PER_CONTROL/120);
      return -((forward-request.targetSpeed)**2 + 3*Math.max(0,startZ-end.z)**2 + Math.max(0,2*(q.x*q.x+q.y*q.y)) + .01*effort/actions.length);
    } finally { world.free(); }
  };
  let rewards: number[] = [];
  for (let i=0;i<ITERATIONS;i++) {
    const result = reverseOnce(mean,{samples:SAMPLES,horizon:HORIZON,temperature:.2,noiseScale:diffusionScales(NODES,.9,.5,.35,i)},normal,evaluate);
    mean=result.mean; rewards=result.rewards;
  }
  return {positions:mean[0].map((x,i)=>map(x,request.joints[i])), cost: -Math.max(...rewards), mean};
}
