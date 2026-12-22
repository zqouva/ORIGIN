import { JointType, type RobotData } from '@/types';
import type { ViewerJointMotionStateValue } from '@/shared/components/3d/robot/types';
import { validProfile, type MotionProfile } from './procedural';
import { curves, ease, type Curve } from './blenderEasing';

export const ANIMATION_PATH = 'origin/animation.json';
export type Pose = Record<string, number>;
export type Frame = { time: number; pose: Pose; interpolation?: Curve };
export type Animation = { version: 1; frames: Frame[]; profile?: MotionProfile };
const empty = (): Animation => ({ version: 1, frames: [] });
export function readAnimation(text: string | undefined): Animation {
  if (!text || text.length > 1_000_000) return empty();
  try {
    const value: unknown = JSON.parse(text);
    if (!value || typeof value !== 'object') return empty();
    const a = value as Animation;
    if (a.version !== 1 || !Array.isArray(a.frames) || a.frames.length > 100) return empty();
    let last = -1;
    for (const frame of a.frames) {
      if (!frame || !Number.isFinite(frame.time) || frame.time < 0 || frame.time > 3600 || frame.time <= last || !frame.pose || typeof frame.pose !== 'object' || Array.isArray(frame.pose) || Object.keys(frame.pose).length > 1000 || Object.values(frame.pose).some(n => typeof n !== 'number' || !Number.isFinite(n))) return empty();
      if (frame.interpolation !== undefined && !curves.includes(frame.interpolation)) return empty();
      last = frame.time;
    }
    return { version: 1, frames: a.frames, ...(validProfile(a.profile) ? { profile: a.profile } : {}) };
  } catch { return empty(); }
}
export function capturePose(robot: RobotData, motion: Record<string, ViewerJointMotionStateValue>): Pose {
  const result: Pose = {};
  for (const [id, joint] of Object.entries(robot.joints)) {
    if (![JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(joint.type)) continue;
    const angle = motion[id]?.angle ?? joint.angle ?? 0;
    if (Number.isFinite(angle)) result[id] = angle;
  }
  return result;
}
/** Missing joint keys inherit the current workspace pose, not the next keyframe. */
export function interpolate(frames: Frame[], time: number, baseline: Pose = {}): Pose {
  if (!frames.length) return {};
  const ids = new Set(frames.flatMap(frame => Object.keys(frame.pose)));
  const fullPose = (frame: Frame): Pose => Object.fromEntries(
    [...ids].map(id => [id, frame.pose[id] ?? baseline[id] ?? 0]),
  );
  if (time <= frames[0].time) return fullPose(frames[0]);
  const last = frames[frames.length - 1];
  if (time >= last.time) return fullPose(last);
  const index = frames.findIndex(frame => frame.time >= time);
  const a = fullPose(frames[index - 1]), b = fullPose(frames[index]);
  const t = ease(frames[index - 1].interpolation ?? 'linear', (time - frames[index - 1].time) / (frames[index].time - frames[index - 1].time));
  return Object.fromEntries([...ids].map(id => [id, a[id] + (b[id] - a[id]) * t]));
}

/** Move one key without silently overwriting another key or mutating the saved poses. */
export function retimeFrame(frames: Frame[], from: number, to: number): Frame[] {
  if (!Number.isFinite(to) || to < 0 || to > 3600) throw new Error('Enter a time from 0 to 3600 seconds.');
  const frame = frames.find(f => f.time === from);
  if (!frame) throw new Error('Select a keyframe first.');
  if (to !== from && frames.some(f => f.time === to)) throw new Error('A keyframe already exists at that time.');
  return frames.map(f => f === frame ? { ...f, time: to } : f).sort((a, b) => a.time - b.time);
}

/** Change one explicitly keyed channel without mutating or inventing other keys. */
export function setKeyValue(frames: Frame[], time: number, joint: string, value: number): Frame[] {
  if (!Number.isFinite(value)) throw new Error('Enter a finite joint value.');
  const frame = frames.find(item => item.time === time);
  if (!frame || !Object.hasOwn(frame.pose, joint)) throw new Error('Select a keyed joint first.');
  return frames.map(item => item === frame ? { ...item, pose: { ...item.pose, [joint]: value } } : item);
}
