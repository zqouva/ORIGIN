/**
 * Reverse update from DIAL-MPC's MBDPI (Apache-2.0), pinned at
 * 871c84f1cefbe9fa9d83a06b05ab4f0243c1a05c. See licenses/dial-mpc/LICENSE.
 * Browser adapter: deterministic injected noise/evaluator, finite checks and a
 * uniform-weight fallback for zero reward variance; no JAX/Brax dependency.
 */
import { quadraticSpline } from './quadraticSpline';
export type Trajectory = number[][];
export interface ReverseOptions { samples: number; horizon: number; temperature: number; noiseScale: number[] }
const clamp = (x: number) => Math.max(-1, Math.min(1, x));

export function interpolateNodes(nodes: Trajectory, horizon: number): Trajectory {
  const count = nodes.length, nu = nodes[0]?.length ?? 0;
  if (count < 3 || horizon < 1 || !Number.isInteger(horizon) || !nu || nodes.some(row => row.length !== nu || !row.every(Number.isFinite))) throw new Error('Invalid trajectory.');
  const times = Array.from({length: count}, (_, i) => i / (count - 1));
  const samples = Array.from({length: horizon + 1}, (_, i) => i / horizon);
  const channels = Array.from({length: nu}, (_, i) => quadraticSpline(times, nodes.map(row => row[i]), samples));
  return samples.map((_, i) => channels.map(channel => channel[i]));
}

export function reverseOnce(mean: Trajectory, options: ReverseOptions, normal: () => number, evaluate: (actions: Trajectory) => number): { mean: Trajectory; rewards: number[]; weights: number[] } {
  const {samples, horizon, temperature, noiseScale} = options, nu = mean[0]?.length ?? 0;
  if (!Number.isInteger(samples) || samples < 1 || samples > 4096 || !Number.isFinite(temperature) || temperature <= 0 || noiseScale.length !== mean.length || noiseScale.some(x => !Number.isFinite(x) || x < 0)) throw new Error('Invalid diffusion parameters.');
  interpolateNodes(mean, horizon);
  const candidates: Trajectory[] = Array.from({length: samples}, () => mean.map((row, i) => row.map(value => {
    const noise = normal();
    if (!Number.isFinite(noise)) throw new Error('Invalid diffusion noise.');
    return clamp(i === 0 ? value : value + noise * noiseScale[i]);
  })));
  candidates.push(mean.map(row => row.map(clamp)));
  const rewards = candidates.map(candidate => evaluate(interpolateNodes(candidate, horizon)));
  if (!rewards.every(Number.isFinite)) throw new Error('Non-finite rollout reward.');
  const average = rewards.reduce((a, b) => a + b, 0) / rewards.length;
  const std = Math.sqrt(rewards.reduce((a, b) => a + (b - average) ** 2, 0) / rewards.length);
  // Upstream divides by zero for equal rewards; use a uniform distribution instead.
  const logits = rewards.map(value => std < 1e-12 ? 0 : (value - rewards[rewards.length - 1]) / std / temperature);
  const max = Math.max(...logits), raw = logits.map(value => Math.exp(value - max)), sum = raw.reduce((a, b) => a + b, 0);
  const weights = raw.map(value => value / sum);
  return { mean: mean.map((row, i) => row.map((_, j) => candidates.reduce((total, candidate, n) => total + weights[n] * candidate[i][j], 0))), rewards, weights };
}

export function diffusionScales(nodes: number, horizonFactor: number, trajectoryFactor: number, sigma: number, iteration: number): number[] {
  if (!Number.isInteger(nodes) || nodes < 3 || ![horizonFactor, trajectoryFactor, sigma].every(x => Number.isFinite(x) && x >= 0) || !Number.isInteger(iteration) || iteration < 0) throw new Error('Invalid diffusion schedule.');
  return Array.from({length: nodes}, (_, i) => sigma * horizonFactor ** (nodes - 1 - i) * trajectoryFactor ** iteration);
}

export function shiftNodes(nodes: Trajectory, horizon: number, steps = 1): Trajectory {
  if (horizon < 2 || !Number.isInteger(steps) || steps < 1 || steps > horizon + 1) throw new Error('Invalid horizon shift.');
  const actions = interpolateNodes(nodes, horizon);
  const shifted = [...actions.slice(steps), ...Array.from({length: steps}, () => actions[0].map(() => 0))];
  const points = shifted.map((_, i) => i / horizon), nodesAt = nodes.map((_, i) => i / (nodes.length - 1));
  const columns = nodes[0].map((_, j) => quadraticSpline(points, shifted.map(row => row[j]), nodesAt));
  return nodesAt.map((_, i) => columns.map(col => col[i]));
}
