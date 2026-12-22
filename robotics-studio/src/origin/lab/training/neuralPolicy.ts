/** Small experimental deep policy trained with episodic REINFORCE in private Rapier worlds. */
export const OBSERVATIONS = 11;
const HIDDEN = 16;
export type TrainingJoint = { id: string; handle: number; lower: number; upper: number; neutral: number };
export type Policy = {
  format: 'origin-neural-policy'; version: 1; algorithm: 'REINFORCE';
  observations: string[]; joints: TrainingJoint[]; hidden: number;
  weights: { w1: number[]; b1: number[]; w2: number[]; b2: number[]; w3: number[]; b3: number[] };
  training: { goal: string; episodes: number; meanReward: number; note: string; merge?: { secondWeight: number; parents: [{goal:string;episodes:number;meanReward:number},{goal:string;episodes:number;meanReward:number}] } };
};
export interface BodyState {
  translation(): {x: number; y: number; z: number};
  rotation(): {x: number; y: number; z: number; w: number};
  linvel(): {x: number; y: number; z: number};
  angvel(): {x: number; y: number; z: number};
}
export const observationNames = ['height','qx','qy','qz','qw','vx','vy','vz','wx','wy','wz'];
const clamp = (x: number, min: number, max: number) => Math.max(min, Math.min(max, x));
export function observe(body: BodyState): number[] {
  const p = body.translation(), q = body.rotation(), v = body.linvel(), w = body.angvel();
  const result = [p.z, q.x, q.y, q.z, q.w, v.x, v.y, v.z, w.x, w.y, w.z];
  if (!result.every(Number.isFinite)) throw new Error('Physics returned a non-finite observation.');
  return result.map(value => clamp(value, -5, 5));
}
export function makeRandom(seed: number) {
  let value = seed >>> 0, spare: number | undefined;
  const uniform = () => ((value = (Math.imul(value, 1664525) + 1013904223) >>> 0) + 1) / 4294967297;
  const normal = () => { if (spare !== undefined) { const result = spare; spare = undefined; return result; } const r = Math.sqrt(-2 * Math.log(uniform())), t = 2 * Math.PI * uniform(); spare = r * Math.sin(t); return r * Math.cos(t); };
  return { uniform, normal };
}
export function createPolicy(joints: TrainingJoint[], seed: number, goal: string): Policy {
  if (!joints.length || joints.length > 12 || joints.some(j => !j.id || ![j.handle,j.lower,j.upper,j.neutral].every(Number.isFinite) || j.lower >= j.upper || j.neutral < j.lower || j.neutral > j.upper)) throw new Error('Choose 1–12 valid, bounded joints.');
  const random = makeRandom(seed), init = (n: number, scale: number) => Array.from({length:n}, () => random.normal() * scale);
  return {format:'origin-neural-policy',version:1,algorithm:'REINFORCE',observations:[...observationNames],joints:joints.map(j => ({...j})),hidden:HIDDEN,
    weights:{w1:init(HIDDEN*OBSERVATIONS,.12),b1:Array(HIDDEN).fill(0),w2:init(HIDDEN*HIDDEN,.12),b2:Array(HIDDEN).fill(0),w3:init(joints.length*HIDDEN,.04),b3:Array(joints.length).fill(0)},
    training:{goal,episodes:0,meanReward:0,note:'Experimental simulation-only policy; not a validated recovery controller or hardware driver.'}};
}
export function forward(policy: Policy, input: number[]) {
  if (input.length !== OBSERVATIONS || !input.every(Number.isFinite)) throw new Error('Invalid observation.');
  const {w1,b1,w2,b2,w3,b3} = policy.weights, n = policy.hidden;
  const first = b1.map((bias,i) => Math.tanh(bias + input.reduce((sum,x,j) => sum + x*w1[i*OBSERVATIONS+j],0)));
  const second = b2.map((bias,i) => Math.tanh(bias + first.reduce((sum,x,j) => sum + x*w2[i*n+j],0)));
  const mean = b3.map((bias,i) => Math.tanh(bias + second.reduce((sum,x,j) => sum + x*w3[i*n+j],0)));
  if (![...first,...second,...mean].every(Number.isFinite)) throw new Error('Neural policy returned non-finite output.');
  return {input,first,second,mean};
}
export function target(joint: TrainingJoint, action: number): number {
  const amplitude = Math.min(.5, (joint.upper-joint.lower)/2);
  return clamp(joint.neutral + clamp(action,-1,1)*amplitude, joint.lower, joint.upper);
}
export type Experience = ReturnType<typeof forward> & { noise: number[]; reward: number };
/** One Monte Carlo policy-gradient update. Exploration is Gaussian before motor clipping. */
export function learn(policy: Policy, steps: Experience[], baseline: number, learningRate = .008, sigma = .3): void {
  if (!steps.length || !Number.isFinite(baseline)) throw new Error('Invalid training rollout.');
  const n = policy.hidden, {w1,b1,w2,b2,w3,b3} = policy.weights;
  const grad = {w1:w1.map(() => 0),b1:b1.map(() => 0),w2:w2.map(() => 0),b2:b2.map(() => 0),w3:w3.map(() => 0),b3:b3.map(() => 0)};
  let discounted = 0;
  for (let t = steps.length-1; t >= 0; --t) {
    const step = steps[t]; discounted = step.reward + .98*discounted;
    const advantage = clamp((discounted - baseline * (1-Math.pow(.98,steps.length-t))/.02) / Math.max(1,steps.length), -2, 2);
    const d2 = Array(n).fill(0);
    for (let i=0;i<step.mean.length;i++) {
      const d = clamp(advantage*step.noise[i]/sigma,-3,3)*(1-step.mean[i]**2);
      grad.b3[i] += d;
      for (let j=0;j<n;j++) { grad.w3[i*n+j] += d*step.second[j]; d2[j] += d*w3[i*n+j]; }
    }
    const d1 = Array(n).fill(0);
    for (let i=0;i<n;i++) { const d=d2[i]*(1-step.second[i]**2); grad.b2[i]+=d; for(let j=0;j<n;j++) { grad.w2[i*n+j]+=d*step.first[j]; d1[j]+=d*w2[i*n+j]; } }
    for(let i=0;i<n;i++) { const d=d1[i]*(1-step.first[i]**2); grad.b1[i]+=d; for(let j=0;j<OBSERVATIONS;j++) grad.w1[i*OBSERVATIONS+j]+=d*step.input[j]; }
  }
  for (const key of Object.keys(grad) as (keyof typeof grad)[]) for(let i=0;i<grad[key].length;i++) {
    const value = policy.weights[key][i] + learningRate*clamp(grad[key][i]/steps.length,-1,1);
    if (!Number.isFinite(value)) throw new Error('Training diverged.');
    policy.weights[key][i] = clamp(value,-5,5);
  }
}

/** Validate imported weights against this exact simulation's joints and limits. */
export function importPolicy(value: unknown, available: TrainingJoint[]): Policy {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid policy file.');
  const candidate = value as Policy;
  if (candidate.format !== 'origin-neural-policy' || candidate.version !== 1 || candidate.algorithm !== 'REINFORCE' || candidate.hidden !== HIDDEN || !Array.isArray(candidate.observations) || candidate.observations.join('|') !== observationNames.join('|') || !Array.isArray(candidate.joints) || candidate.joints.length < 1 || candidate.joints.length > 12 || !candidate.weights || !candidate.training || !['recover','balance'].includes(candidate.training.goal)) throw new Error('Unsupported policy format.');
  const keys = ['w1','b1','w2','b2','w3','b3'] as const;
  const lengths = [HIDDEN*OBSERVATIONS,HIDDEN,HIDDEN*HIDDEN,HIDDEN,candidate.joints.length*HIDDEN,candidate.joints.length];
  for (let i=0;i<keys.length;i++) {
    const values = candidate.weights[keys[i]];
    if (!Array.isArray(values) || values.length !== lengths[i] || values.some(x => typeof x !== 'number' || !Number.isFinite(x) || Math.abs(x)>5)) throw new Error('Invalid neural weights.');
  }
  const seen = new Set<string>();
  const joints = candidate.joints.map(joint => {
    if (!joint || typeof joint.id !== 'string' || seen.has(joint.id)) throw new Error('Invalid or duplicate policy joint.');
    seen.add(joint.id);
    const match = available.find(item => item.id === joint.id);
    if (!match || ![joint.lower,joint.upper,joint.neutral].every(Number.isFinite) || Math.abs(match.lower-joint.lower)>1e-5 || Math.abs(match.upper-joint.upper)>1e-5 || Math.abs(match.neutral-joint.neutral)>1e-5) throw new Error(`Policy joint or limits do not match this simulation: ${joint.id}`);
    return {...match};
  });
  if (!Number.isInteger(candidate.training.episodes) || candidate.training.episodes < 0 || candidate.training.episodes > 500 || !Number.isFinite(candidate.training.meanReward)) throw new Error('Invalid training metadata.');
  let merge: Policy['training']['merge'];
  if (candidate.training.merge !== undefined) {
    const info = candidate.training.merge;
    if (!info || !Number.isFinite(info.secondWeight) || info.secondWeight < 0 || info.secondWeight > 1 || !Array.isArray(info.parents) || info.parents.length !== 2 || info.parents.some(parent => !parent || !['recover','balance'].includes(parent.goal) || !Number.isInteger(parent.episodes) || parent.episodes < 0 || parent.episodes > 500 || !Number.isFinite(parent.meanReward))) throw new Error('Invalid merge metadata.');
    const parent = (p: typeof info.parents[number]) => ({goal:p.goal,episodes:p.episodes,meanReward:p.meanReward});
    merge = {secondWeight:info.secondWeight,parents:[parent(info.parents[0]),parent(info.parents[1])]};
  }
  return {format:'origin-neural-policy',version:1,algorithm:'REINFORCE',hidden:HIDDEN,observations:[...observationNames],joints,weights:{w1:[...candidate.weights.w1],b1:[...candidate.weights.b1],w2:[...candidate.weights.w2],b2:[...candidate.weights.b2],w3:[...candidate.weights.w3],b3:[...candidate.weights.b3]},training:{goal:candidate.training.goal,episodes:candidate.training.episodes,meanReward:candidate.training.meanReward,note:merge ? 'Merged simulation-only policy. The merged policy has not been evaluated.' : 'Imported simulation-only policy; not a validated controller or hardware driver.',...(merge ? {merge} : {})}};
}


/** Parameter interpolation only: this does not guarantee combining learned skills. */
export function mergePolicies(first: Policy, second: Policy, secondWeight: number): Policy {
  if (!Number.isFinite(secondWeight) || secondWeight < 0 || secondWeight > 1) throw new Error('Merge weight must be between 0 and 1.');
  if (!Array.isArray(first?.joints)) throw new Error('Invalid first policy.');
  const a = importPolicy(first, first.joints), b = importPolicy(second, first.joints);
  if (a.joints.length !== b.joints.length || a.joints.some((joint,index) => joint.id !== b.joints[index].id)) throw new Error('Models must use exactly the same joints in the same order.');
  const weights = {} as Policy['weights'];
  for (const key of Object.keys(a.weights) as (keyof Policy['weights'])[]) weights[key] = a.weights[key].map((value,index) => value*(1-secondWeight) + b.weights[key][index]*secondWeight);
  const parent = (p: Policy) => ({goal:p.training.goal,episodes:p.training.episodes,meanReward:p.training.meanReward});
  return {...a,weights,training:{goal:a.training.goal,episodes:0,meanReward:0,note:'Weighted parameter average; not evaluated, no skill-retention guarantee, simulation only.',merge:{secondWeight,parents:[parent(a),parent(b)]}}};
}
