import RAPIER from '@dimforge/rapier3d-compat';
import { createPolicy, forward, learn, makeRandom, observe, target, type Experience, type Policy, type TrainingJoint } from './neuralPolicy';

export type TrainingRequest = {snapshot: Uint8Array; rootHandle: number; bodyHandles: number[]; joints: TrainingJoint[]; goal: 'recover'|'balance'; episodes: number; steps: number; targetHeight: number; seed: number};
/** Isolated per-episode worlds. The displayed simulator is never used as training state. */
export class TrainingEngine {
  readonly policy: Policy;
  private readonly random: ReturnType<typeof makeRandom>;
  private baseline = 0;
  private total = 0;
  constructor(readonly config: TrainingRequest) {
    if (!(config.snapshot instanceof Uint8Array) || config.snapshot.length > 50*1024*1024 || !config.bodyHandles.length || config.bodyHandles.length > 60 || !config.bodyHandles.includes(config.rootHandle) || !Number.isInteger(config.episodes) || config.episodes < 2 || config.episodes > 500 || !Number.isInteger(config.steps) || config.steps < 20 || config.steps > 200 || !Number.isFinite(config.targetHeight) || config.targetHeight < .1 || config.targetHeight > 3 || !['recover','balance'].includes(config.goal)) throw new Error('Invalid training configuration.');
    this.policy = createPolicy(config.joints, config.seed, config.goal);
    this.random = makeRandom(config.seed + 1);
  }
  runEpisode(episode: number) {
    const c = this.config, world = RAPIER.World.restoreSnapshot(c.snapshot);
    try {
      const root = world.getRigidBody(c.rootHandle);
      if (!root) throw new Error('Root body is missing from the simulation snapshot.');
      const bodies = c.bodyHandles.map(handle => { const body = world.getRigidBody(handle); if (!body) throw new Error('Robot body is missing.'); return body; });
      const motors = c.joints.map(j => { const motor = world.getImpulseJoint(j.handle); if (!(motor instanceof RAPIER.UnitImpulseJoint)) throw new Error(`Motor not found: ${j.id}`); return motor; });
      // Rotate the whole assembly around the root to start sideways. This is an
      // approximate synthetic initial condition, not a calibrated fall dataset.
      if (c.goal === 'recover') placeSideways(bodies, root, episode);
      const history: Experience[] = [];
      let rewardSum = 0;
      for (let step=0;step<c.steps;step++) {
        const pass = forward(this.policy,observe(root));
        const noise = pass.mean.map(() => this.random.normal());
        let effort = 0;
        motors.forEach((motor,i) => { const action = Math.max(-1,Math.min(1,pass.mean[i]+.3*noise[i])); effort += action*action; motor.configureMotorPosition(target(c.joints[i],action),8,2); motor.body1().wakeUp(); motor.body2().wakeUp(); });
        for(let i=0;i<4;i++) world.step();
        const state = observe(root), upright = Math.max(-1,Math.min(1,1-2*(state[1]**2+state[2]**2)));
        const height = Math.max(0,Math.min(1,state[0]/c.targetHeight));
        const reward = .55*upright + .45*height - .005*effort/motors.length - .002*(state[8]**2+state[9]**2);
        if (!Number.isFinite(reward)) throw new Error('Physics produced a non-finite reward.');
        history.push({...pass,noise,reward}); rewardSum += reward;
      }
      const average = rewardSum/c.steps;
      learn(this.policy,history,this.baseline);
      this.baseline = episode === 0 ? average : .9*this.baseline+.1*average;
      this.total += average;
      this.policy.training.episodes = episode+1;
      this.policy.training.meanReward = this.total/(episode+1);
      return {episode:episode+1,episodes:c.episodes,reward:average,meanReward:this.policy.training.meanReward};
    } finally { world.free(); }
  }
}

/** Place a whole rigid-body assembly on an approximate side pose without changing joint frames. */
export function placeSideways(bodies: RAPIER.RigidBody[], root: RAPIER.RigidBody, episode: number) {
  const rootPos = root.translation(), sign = episode % 2 ? -1 : 1;
  const original = bodies.map(body => ({body,p:body.translation(),q:body.rotation()}));
  const minZ = Math.min(...original.map(({p}) => rootPos.z-sign*(p.x-rootPos.x)));
  const shift = .25-minZ, a = sign*Math.SQRT1_2, w = Math.SQRT1_2;
  for (const {body,p,q} of original) {
    body.setTranslation({x:rootPos.x+sign*(p.z-rootPos.z),y:p.y,z:rootPos.z-sign*(p.x-rootPos.x)+shift}, true);
    body.setRotation({x:w*q.x+a*q.z,y:w*q.y+a*q.w,z:w*q.z-a*q.x,w:w*q.w-a*q.y}, true);
    body.setLinvel({x:0,y:0,z:0},true); body.setAngvel({x:0,y:0,z:0},true);
  }
}
