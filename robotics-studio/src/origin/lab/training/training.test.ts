import assert from 'node:assert/strict';
import test from 'node:test';
import RAPIER from '@dimforge/rapier3d-compat';
import { DEFAULT_JOINT, DEFAULT_LINK, JointType, type RobotData } from '@/types';
import { createRapierSimulation } from '../rapierPhysics';
import { createPolicy, forward, importPolicy, learn, mergePolicies, target } from './neuralPolicy';
import { TrainingEngine } from './trainingEngine';

const joint = {id:'joint',handle:0,lower:-.6,upper:.6,neutral:0};
test('two-hidden-layer neural policy learns and stays within motor limits', () => {
  const p = createPolicy([joint],42,'balance'), input = Array(11).fill(.2), pass = forward(p,input);
  const before = [...p.weights.w3];
  learn(p, [{...pass,noise:[1],reward:1}], 0);
  assert.notDeepEqual(p.weights.w3,before);
  assert.ok(forward(p,input).mean.every(Number.isFinite));
  assert.ok(target(joint,999) <= .6 && target(joint,-999) >= -.6);
  assert.throws(() => createPolicy([],0,'balance'));
  assert.deepEqual(importPolicy(JSON.parse(JSON.stringify(p)),[{...joint,handle:99}]).joints[0].handle,99);
  assert.throws(() => importPolicy(p,[{...joint,lower:-.3}]));
  const corrupted=JSON.parse(JSON.stringify(p)); corrupted.weights.w1[0]=null;
  assert.throws(() => importPolicy(corrupted,[joint]));
});
test('training makes real Rapier rollouts without mutating the displayed world', async () => {
  await RAPIER.init();
  const robot: RobotData = {name:'test',rootLinkId:'base',links:{base:{...structuredClone(DEFAULT_LINK),id:'base',name:'base'},tip:{...structuredClone(DEFAULT_LINK),id:'tip',name:'tip'}},joints:{joint:{...structuredClone(DEFAULT_JOINT),id:'joint',name:'joint',type:JointType.REVOLUTE,parentLinkId:'base',childLinkId:'tip',limit:{lower:-.6,upper:.6}}}};
  const sim = await createRapierSimulation(robot);
  try {
    const root = sim.bodies.get('base')!, motor = sim.joints.get('joint')!;
    const before = root.translation(), request = {snapshot:sim.world.takeSnapshot(),rootHandle:root.handle,bodyHandles:[...sim.bodies.values()].map(b=>b.handle),joints:[{...joint,handle:motor.handle}],goal:'recover' as const,episodes:2,steps:20,targetHeight:1,seed:42};
    const engine = new TrainingEngine(request), initialWeights = [...engine.policy.weights.w3];
    const one=engine.runEpisode(0), two=engine.runEpisode(1);
    assert.equal(two.episode,2); assert.ok(Number.isFinite(one.reward) && Number.isFinite(two.reward));
    assert.notDeepEqual(engine.policy.weights.w3,initialWeights);
    assert.deepEqual(root.translation(),before);
    assert.equal(JSON.parse(JSON.stringify(engine.policy)).training.episodes,2);
    assert.throws(() => new TrainingEngine({...request,episodes:501}));
  } finally {sim.world.free();}
});

test('merges compatible policy weights without implying skill retention', () => {
  const a=createPolicy([joint],42,'balance'), b=createPolicy([joint],43,'recover');
  a.training.episodes=2; b.training.episodes=3;
  const result=mergePolicies(a,b,.25);
  assert.ok(Math.abs(result.weights.w1[0]-(.75*a.weights.w1[0]+.25*b.weights.w1[0])) < 1e-12);
  assert.deepEqual(result.training.merge?.parents.map(parent=>parent.episodes),[2,3]);
  assert.equal(result.training.episodes,0);
  assert.deepEqual(importPolicy(JSON.parse(JSON.stringify(result)),[joint]).training.merge,result.training.merge);
  assert.deepEqual(mergePolicies(a,b,0).weights,a.weights);
  assert.deepEqual(mergePolicies(a,b,1).weights,b.weights);
  assert.throws(()=>mergePolicies(a,b,-.1));
  assert.throws(()=>mergePolicies(a,b,NaN));
  assert.throws(()=>mergePolicies(a,createPolicy([{...joint,id:'different'}],43,'balance'),.5));
  const reversed=createPolicy([joint,{...joint,id:'other'}],42,'balance');
  const differentOrder=createPolicy([{...joint,id:'other'},joint],42,'balance');
  assert.throws(()=>mergePolicies(reversed,differentOrder,.5),/same order/);
});
