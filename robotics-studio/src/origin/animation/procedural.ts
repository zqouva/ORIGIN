import type { RobotData } from '@/types';
import { JointType } from '@/types';
import type { Frame, Pose } from './animation';

export const ROLES = ['leftLeg', 'rightLeg', 'leftArm', 'rightArm'] as const;
export type Role = typeof ROLES[number];
export type Rig = Record<Role, string>;
export type Pattern = 'stride' | 'wave' | 'breathe';
export type MotionProfile = { rig: Rig; pattern: Pattern; amplitude: number; duration: number };

export function suggestRig(robot: RobotData): Rig {
  const joints = Object.entries(robot.joints).filter(([, j]) => [JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(j.type));
  const find = (...tokens: string[]) => joints.find(([id, j]) => tokens.every(token => `${id} ${j.name}`.toLowerCase().includes(token)))?.[0] ?? '';
  return { leftLeg: find('left', 'hip', 'pitch'), rightLeg: find('right', 'hip', 'pitch'), leftArm: find('left', 'shoulder', 'pitch') || find('left', 'elbow'), rightArm: find('right', 'shoulder', 'pitch') || find('right', 'elbow') };
}
export function defaultProfile(robot: RobotData): MotionProfile { return { rig: suggestRig(robot), pattern: 'stride', amplitude: 0.35, duration: 2 }; }
export function validProfile(value: unknown): value is MotionProfile {
  if (!value || typeof value !== 'object') return false;
  const v = value as MotionProfile;
  return !!v.rig && typeof v.rig === 'object' && ROLES.every(r => typeof v.rig[r] === 'string' && v.rig[r].length <= 300) && ['stride', 'wave', 'breathe'].includes(v.pattern) && Number.isFinite(v.amplitude) && v.amplitude >= 0 && v.amplitude <= 2 && Number.isFinite(v.duration) && v.duration >= 0.2 && v.duration <= 60;
}
/** Deterministic kinematic motion, not MPC, balance, contact, or a hardware controller. */
export function buildMotion(robot: RobotData, base: Pose, profile: MotionProfile, steps = 30): Frame[] {
  if (!validProfile(profile) || !Number.isInteger(steps) || steps < 2 || steps > 98) throw new Error('Invalid motion profile.');
  const ids = ROLES.map(role => profile.rig[role]).filter(Boolean);
  if (!ids.length) throw new Error('Map at least one motion channel.');
  if (new Set(ids).size !== ids.length) throw new Error('Map each joint to only one channel.');
  for (const id of ids) if (!(id in base) || !robot.joints[id]) throw new Error(`Mapped joint not found: ${id}`);
  return Array.from({ length: steps + 1 }, (_, i) => {
    const t = i / steps, phase = Math.sin(t * Math.PI * 2), pose = { ...base };
    ROLES.forEach((role, index) => {
      const id = profile.rig[role]; if (!id) return;
      const joint = robot.joints[id], limits = joint.limit;
      const lower = typeof limits?.lower === 'number' && Number.isFinite(limits.lower) ? limits.lower : -Infinity;
      const upper = typeof limits?.upper === 'number' && Number.isFinite(limits.upper) ? limits.upper : Infinity;
      const gain = profile.pattern === 'stride' ? [1, -1, -0.7, 0.7][index] : profile.pattern === 'wave' ? [0, 0, 1, -1][index] : [0.2, 0.2, 0.35, 0.35][index];
      pose[id] = Math.min(upper, Math.max(lower, base[id] + phase * profile.amplitude * gain));
    });
    return { time: i === steps ? profile.duration : Math.round(t * profile.duration * 1e6) / 1e6, pose };
  });
}
