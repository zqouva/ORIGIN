import { JointType, type RobotData } from '@/types';
import type { SimRobot } from './rapierPhysics';

/** Apply virtual position targets to Rapier motors, never physical devices. */
export function driveCodeMotors(simulation: SimRobot, snapshot: RobotData, pose: Record<string, number>, previouslyDriven = new Set<string>()): number {
  const driven = new Set<string>();
  for (const [id, value] of Object.entries(pose)) {
    const joint = snapshot.joints[id], motor = simulation.joints.get(id);
    if (!joint || !motor || !Number.isFinite(value)) continue;
    if (![JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(joint.type)) continue;
    if ((Number.isFinite(joint.limit?.lower) && value < joint.limit!.lower!) || (Number.isFinite(joint.limit?.upper) && value > joint.limit!.upper!)) continue;
    motor.configureMotorPosition(joint.type === JointType.PRISMATIC ? value : value - (joint.angle ?? 0), 8, 2);
    motor.body1().wakeUp(); motor.body2().wakeUp(); driven.add(id);
  }
  // Removing a target must release the old position motor instead of holding it indefinitely.
  for (const id of previouslyDriven) if (!driven.has(id)) simulation.joints.get(id)?.configureMotorVelocity(0, 0);
  previouslyDriven.clear(); driven.forEach(id => previouslyDriven.add(id));
  return driven.size;
}
