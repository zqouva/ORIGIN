/** Browser implementation of the diffusion scan and receding-horizon shift in
 * DIAL-MPC dial_core.py (Apache-2.0). It accepts an external environment and
 * random source; it does not implement JAX PRNG, MuJoCo/Brax or task models. */
import { diffusionScales, reverseOnce, shiftNodes, type Trajectory } from './reverse';

export interface DialOptimizerConfig {
  samples: number; horizon: number; nodes: number; iterations: number;
  initialIterations: number; temperature: number; horizonFactor: number;
  trajectoryFactor: number; sigma: number;
}
export const UPSTREAM_DIAL_DEFAULTS: Readonly<DialOptimizerConfig> = {
  samples: 2048, horizon: 16, nodes: 5, iterations: 2, initialIterations: 10,
  temperature: .06, horizonFactor: .9, trajectoryFactor: .5, sigma: 1,
};
export type DialPlan = { mean: Trajectory; rewards: number[]; weights: number[]; passes: number };

/** Run the upstream scan over the provided evaluator. The caller owns environment
 * cloning and should return mean step reward for the full interpolated horizon. */
export function optimizeDial(initial: Trajectory, config: DialOptimizerConfig, normal: () => number, evaluate: (actions: Trajectory) => number, coldStart = false, shift = 0): DialPlan {
  if (initial.length !== config.nodes || !Number.isInteger(config.iterations) || !Number.isInteger(config.initialIterations) || config.iterations < 1 || config.initialIterations < 1 || config.iterations > 100 || config.initialIterations > 100 || !Number.isInteger(shift) || shift < 0 || shift > config.horizon + 1) throw new Error('Invalid DIAL optimizer configuration.');
  let mean = shift ? shiftNodes(initial, config.horizon, shift) : initial.map(row => [...row]);
  let rewards: number[] = [], weights: number[] = [];
  const passes = coldStart ? config.initialIterations : config.iterations;
  for (let i = 0; i < passes; i++) {
    const result = reverseOnce(mean, {
      samples: config.samples, horizon: config.horizon, temperature: config.temperature,
      noiseScale: diffusionScales(config.nodes, config.horizonFactor, config.trajectoryFactor, config.sigma, i),
    }, normal, evaluate);
    mean = result.mean; rewards = result.rewards; weights = result.weights;
  }
  return { mean, rewards, weights, passes };
}
