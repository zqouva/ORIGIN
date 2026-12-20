/** Prefer both humanoid legs for the experimental 12-coordinate rollout.
 * This selection policy is not a balance or locomotion controller. */
export function selectControlJointIndices(names: string[], maxJoints = 12): number[] {
  const legNames = ['left', 'right'].flatMap(side =>
    ['hip_yaw', 'hip_roll', 'hip_pitch', 'knee', 'ankle_pitch', 'ankle_roll']
      .map(part => `${side}_${part}_joint`));
  const legIndices = legNames.map(name => names.indexOf(name));
  if (maxJoints >= legNames.length && legIndices.every(index => index >= 0)) return legIndices;
  return names.slice(0, maxJoints).map((_, index) => index);
}
