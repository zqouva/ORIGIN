import { JointType, type RobotData } from '@/types';
import { interpolate, type Animation } from '../animation/animation';
import type { SimRobot } from './rapierPhysics';

/** Experimental virtual position targets; never writes commands to hardware. */
export function driveAnimationMotors(simulation: SimRobot, robot: RobotData, animation: Animation, seconds: number) {
  const end = animation.frames.at(-1)?.time ?? 0;
  if (!end || animation.frames.length < 2) return;
  const base = Object.fromEntries(Object.entries(robot.joints).map(([id, joint]) => [id, joint.angle ?? 0]));
  const pose = interpolate(animation.frames, seconds % end, base);
  for (const [id, value] of Object.entries(pose)) {
    const joint = robot.joints[id], motor = simulation.joints.get(id);
    if (!joint || !motor || !Number.isFinite(value)) continue;
    const lo = Number.isFinite(joint.limit?.lower) ? joint.limit!.lower! : -Infinity;
    const hi = Number.isFinite(joint.limit?.upper) ? joint.limit!.upper! : Infinity;
    const target = Math.max(lo, Math.min(hi, value));
    // Hinge coordinates are relative to the snapshot pose; prismatic coordinates are absolute.
    motor.configureMotorPosition(joint.type === JointType.PRISMATIC ? target : target - (joint.angle ?? 0), 8, 2);
    motor.body1().wakeUp(); motor.body2().wakeUp();
  }
}
